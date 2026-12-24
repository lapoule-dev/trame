//! Terminators and padding, lowered to plans, and the plans run on bytes by
//! the reference engine. The value of a field is said twice, by the data and
//! by what a plan compares with a constant: both are asked on the same
//! bytes.

use trame_core::json::json;
use trame_core::lower::{Cut, Ender, Lowered, Reading, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn lowered(source: &str) -> Lowered {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    lower(&library).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

/// The data a plan finds in these bytes.
fn data_of(lowered: &Lowered, input: &[u8]) -> String {
    assert_eq!(lowered.unread, Vec::<String>::new());
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// The fields a plan finds in these bytes, in the order they are read, as
/// `field start..end, ...`; `no match` when it does not match.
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

/// The data a description finds in these bytes.
fn data(source: &str, input: &[u8]) -> String {
    data_of(&lowered(source), input)
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}")
}

/// A field `x` with these keys, then a field `same` that is read only when
/// `x` is this constant.
fn compared(keys: &str, constant: &str) -> String {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    described(&format!(
        "seq:\n  - id: x\n{keys}  - id: same\n    size: 0\n    if: 'x == {constant}'\n"
    ))
}

/// What `x` is in these bytes as the data gives it, and whether the plan
/// finds it equal to the constant.
fn value(keys: &str, input: &[u8], constant: &str) -> (String, bool) {
    let data = data(&compared(keys, constant), input);
    let rest = data
        .strip_prefix("{\"x\":")
        .unwrap_or_else(|| panic!("{keys}: {data}"));
    match rest.strip_suffix(",\"same\":\"\"}") {
        Some(value) => (value.to_string(), true),
        None => (rest.strip_suffix('}').unwrap().to_string(), false),
    }
}

fn hex(bytes: &[u8]) -> String {
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("\"{digits}\"")
}

/// A list of bytes as an expression writes it.
fn list(bytes: &[u8]) -> String {
    format!("{bytes:?}")
}

/// Every word over these letters, up to a length, the short ones first.
fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

#[test]
fn the_terminator_is_looked_for_before_the_padding() {
    // Each line: the keys of six bytes, the bytes, their value.
    let cases: [(&str, &[u8], &[u8]); 16] = [
        // Padding alone is taken off the end, and only there.
        ("pad-right: 0x2e", b"ab....", b"ab"),
        ("pad-right: 0x2e", b"a.b...", b"a.b"),
        ("pad-right: 0x2e", b"......", b""),
        // A terminator alone ends the value at its first place.
        ("terminator: 0x2e", b"ab.c.d", b"ab"),
        ("terminator: 0x2e\ninclude: true", b"ab.c.d", b"ab."),
        ("terminator: 0x2e", b"abcdef", b"abcdef"),
        // The same byte for both. The terminator is found among all the
        // bytes, the padding included: when it is part of the value, the
        // value ends with it.
        ("terminator: 0x2e\npad-right: 0x2e", b"ab....", b"ab"),
        (
            "terminator: 0x2e\ninclude: true\npad-right: 0x2e",
            b"ab....",
            b"ab.",
        ),
        (
            "terminator: 0x2e\ninclude: true\npad-right: 0x2e",
            b"......",
            b".",
        ),
        (
            "terminator: 0x2e\ninclude: true\npad-right: 0x2e",
            b"a.b...",
            b"a.",
        ),
        (
            "terminator: 0x2e\ninclude: true\npad-right: 0x2e",
            b"abcdef",
            b"abcdef",
        ),
        // Different bytes. Padding before the terminator stays, and what
        // follows the terminator is not looked at.
        ("terminator: 0x3b\npad-right: 0x2e", b"ab..;.", b"ab.."),
        (
            "terminator: 0x3b\ninclude: true\npad-right: 0x2e",
            b"ab..;.",
            b"ab..;",
        ),
        ("terminator: 0x3b\npad-right: 0x2e", b"ab;c..", b"ab"),
        // No terminator: the padding is taken off.
        ("terminator: 0x3b\npad-right: 0x2e", b"ab....", b"ab"),
        (
            "terminator: 0x3b\ninclude: true\npad-right: 0x2e",
            b"ab.c..",
            b"ab.c",
        ),
    ];
    for (keys, input, expected) in cases {
        // Bytes, and the same bytes as a string: the data and the plan
        // give one value.
        let bytes = format!("size: 6\n{keys}");
        let other = [expected, b"."].concat();
        // An empty list is not taken as bytes: no bytes are compared with it.
        if !expected.is_empty() {
            let found = value(&bytes, input, &list(expected));
            assert_eq!(found, (hex(expected), true), "{keys} {input:?}");
        }
        // And it is no other constant.
        let found = value(&bytes, input, &list(&other));
        assert_eq!(found, (hex(expected), false), "{keys} {input:?}");
        // Nor what it starts with.
        if let [start @ .., _] = expected
            && !start.is_empty()
        {
            let found = value(&bytes, input, &list(start));
            assert_eq!(found, (hex(expected), false), "{keys} {input:?}");
        }
        let text = String::from_utf8(expected.to_vec()).unwrap();
        let string = format!("type: str\n{bytes}");
        let found = value(&string, input, &format!("\"{text}\""));
        assert_eq!(found, (format!("\"{text}\""), true), "{keys} {input:?}");
        let found = value(&string, input, &format!("\"{text}.\""));
        assert_eq!(found, (format!("\"{text}\""), false), "{keys} {input:?}");
    }
}

#[test]
fn what_follows_the_bytes_counted_does_not_depend_on_the_terminator() {
    // In counted bytes a terminator is always passed over, and a stream
    // that ends before one is no error: `consume` and `eos-error` change
    // neither the value nor where the next field starts.
    let cut = |keys: &str| {
        let source = described(&format!(
            "seq:\n  - id: x\n    size: 4\n    terminator: 0x2e\n    pad-right: 0x20\n{keys}  - id: next\n    type: u1\n"
        ));
        let lowered = lowered(&source);
        let found = [b"a.b ", b"ab  ", b"abcd", b"...."].map(|input: &[u8; 4]| {
            let input = [&input[..], &[7]].concat();
            data_of(&lowered, &input)
        });
        (lowered.fields[0].reading.clone(), found)
    };
    let plain = cut("");
    let expected = Reading::Bytes(Cut {
        pad: Some(0x20),
        terminator: Some(Ender {
            byte: 0x2e,
            width: 1,
            included: false,
        }),
    });
    assert_eq!(plain.0, expected);
    let values = ["61", "6162", "61626364", ""];
    assert_eq!(
        plain.1,
        values.map(|value| format!("{{\"x\":\"{value}\",\"next\":7}}"))
    );
    for keys in [
        "    consume: false\n",
        "    eos-error: false\n",
        "    consume: false\n    eos-error: false\n",
    ] {
        assert_eq!(cut(keys), plain, "{keys}");
    }
    let kept = cut("    include: true\n    consume: false\n    eos-error: false\n");
    let values = ["612e", "6162", "61626364", "2e"];
    assert_eq!(
        kept.1,
        values.map(|value| format!("{{\"x\":\"{value}\",\"next\":7}}"))
    );
}

/// The value of bytes as Kaitai's test suite shows it: up to the first
/// terminator, or without the padding when there is no terminator.
fn value_of(bytes: &[u8], pad: Option<u8>, ender: Option<(u8, bool)>) -> Vec<u8> {
    if let Some((ender, included)) = ender
        && let Some(at) = bytes.iter().position(|byte| *byte == ender)
    {
        return bytes[..at + usize::from(included)].to_vec();
    }
    let padding = bytes.iter().rev().take_while(|byte| Some(**byte) == pad);
    bytes[..bytes.len() - padding.count()].to_vec()
}

#[test]
fn the_data_and_the_plan_give_one_value_whatever_the_bytes() {
    let letters = *b"a. ";
    let constants = words(&letters, 3)[1..].to_vec();
    let inputs = words(&letters, 4);
    assert_eq!((constants.len(), inputs.len()), (39, 121));
    for pad in [None, Some(b'.'), Some(b' ')] {
        for ender in [None, Some((b'.', false)), Some((b'.', true))] {
            // `x`, then a structure whose one field is named after the
            // constant that `x` is.
            let mut source =
                described("seq:\n  - id: len\n    type: u1\n  - id: x\n    size: len\n");
            if let Some(pad) = pad {
                source.push_str(&format!("    pad-right: {pad}\n"));
            }
            if let Some((ender, include)) = ender {
                source.push_str(&format!(
                    "    terminator: {ender}\n    include: {include}\n"
                ));
            }
            source.push_str("  - id: is\n    type:\n      switch-on: x\n      cases:\n");
            for (at, constant) in constants.iter().enumerate() {
                source.push_str(&format!("        '{constant:?}': c{at}\n"));
            }
            source.push_str("types:\n");
            for at in 0..constants.len() {
                source.push_str(&format!(
                    "  c{at}:\n    seq:\n      - id: c{at}\n        size: 0\n"
                ));
            }
            let lowered = lowered(&source);
            for input in &inputs {
                let value = value_of(input, pad, ender);
                let mut expected = format!("{{\"len\":{},\"x\":{}", input.len(), hex(&value));
                if let Some(at) = constants.iter().position(|constant| *constant == value) {
                    expected.push_str(&format!(",\"is\":{{\"c{at}\":\"\"}}"));
                }
                expected.push('}');
                let bytes = [&[input.len() as u8], &input[..], b"rest"].concat();
                let found = data_of(&lowered, &bytes);
                assert_eq!(found, expected, "{input:?} {pad:?} {ender:?}");
            }
        }
    }
}

/// Text in UTF-16, the low byte of each code unit first.
fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A string `s` with these keys, then what is left of the stream.
fn ended(keys: &str) -> String {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    described(&format!(
        "seq:\n  - id: s\n{keys}  - id: rest\n    size-eos: true\n"
    ))
}

#[test]
fn a_string_in_utf_16_ends_at_a_zero_of_two_bytes_at_an_even_place() {
    // "a", U+0200, "b": the high byte of "a" and the low byte of U+0200
    // are two zero bytes side by side, at an odd place.
    let text = utf16("a\u{200}b");
    assert_eq!(text, [0x61, 0, 0, 2, 0x62, 0]);
    let input = [&text[..], &[0, 0, 0x63, 0]].concat();
    let strz = "type: strz\nencoding: UTF-16LE";
    let source = ended(strz);
    let found = lowered(&source);
    // The field is the value: the terminator comes after it, and is
    // passed over whole.
    assert_eq!(spans(&found, &input), "t/s 0..6, t/rest 8..10");
    assert_eq!(data_of(&found, &input), r#"{"s":"aȀb","rest":"6300"}"#);
    // The terminator written out is one byte: the first that is zero.
    let written = ended("type: str\nterminator: 0\nencoding: utf-16le");
    let expected = r#"{"s":{"encoding":"utf-16le","bytes":"61"},"rest":"0002620000006300"}"#;
    assert_eq!(data(&written, &input), expected);
    // Left for the next field, or part of the value.
    let left = ended(&format!("{strz}\nconsume: false"));
    assert_eq!(spans(&lowered(&left), &input), "t/s 0..6, t/rest 6..10");
    assert_eq!(data(&left, &input), r#"{"s":"aȀb","rest":"00006300"}"#);
    let kept = ended(&format!("{strz}\ninclude: true"));
    assert_eq!(spans(&lowered(&kept), &input), "t/s 0..8, t/rest 8..10");
    assert_eq!(data(&kept, &input), r#"{"s":"aȀb\u0000","rest":"6300"}"#);
    // An empty string is its terminator alone.
    assert_eq!(data(&source, &[0, 0, 7]), r#"{"s":"","rest":"07"}"#);

    // No zero of two bytes at an even place: the stream ends first, which
    // is an error unless the description says otherwise.
    let unended: [&[u8]; 4] = [&text, &text[..5], &[0x61, 0, 0], &[]];
    for input in unended {
        assert_eq!(data(&source, input), "no match", "{input:?}");
        assert_eq!(data(&left, input), "no match", "{input:?}");
        assert_eq!(data(&kept, input), "no match", "{input:?}");
    }
    let open = ended(&format!("{strz}\neos-error: false"));
    assert_eq!(data(&open, &input), r#"{"s":"aȀb","rest":"6300"}"#);
    assert_eq!(data(&open, &text), r#"{"s":"aȀb","rest":""}"#);
    assert_eq!(data(&open, &[]), r#"{"s":"","rest":""}"#);
    // A stream that ends inside a code unit: the value is all of it, which
    // is not text.
    let odd = r#"{"s":{"encoding":"UTF-16LE","bytes":"6100000262"},"rest":""}"#;
    assert_eq!(data(&open, &text[..5]), odd);
    assert_eq!(spans(&lowered(&open), &text[..5]), "t/s 0..5, t/rest 5..5");
    let odd = r#"{"s":{"encoding":"UTF-16LE","bytes":"610000"},"rest":""}"#;
    assert_eq!(data(&open, &[0x61, 0, 0]), odd);
    for keys in ["consume: false", "include: true"] {
        let open = ended(&format!("{strz}\neos-error: false\n{keys}"));
        assert_eq!(data(&open, &text), r#"{"s":"aȀb","rest":""}"#, "{keys}");
        let odd = r#"{"s":{"encoding":"UTF-16LE","bytes":"6100000262"},"rest":""}"#;
        assert_eq!(data(&open, &text[..5]), odd, "{keys}");
    }
    let open = ended(&format!("{strz}\neos-error: false\nconsume: false"));
    assert_eq!(data(&open, &input), r#"{"s":"aȀb","rest":"00006300"}"#);
    let open = ended(&format!("{strz}\neos-error: false\ninclude: true"));
    assert_eq!(data(&open, &input), r#"{"s":"aȀb\u0000","rest":"6300"}"#);

    // The high byte first: the zero bytes of U+0200 and of "b" are side by
    // side at an odd place.
    let big = [0, 0x61, 2, 0, 0, 0x62, 0, 0, 0, 0x63];
    let source = ended("type: strz\nencoding: UTF-16BE");
    assert_eq!(data(&source, &big), r#"{"s":"aȀb","rest":"0063"}"#);
}

#[test]
fn only_the_zero_of_a_wide_string_is_wide() {
    // Four bytes in UTF-32: "a", then U+10000, whose two low bytes are
    // zero.
    let input = [0x61, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 7];
    let source = ended("type: strz\nencoding: UTF-32LE");
    let expected = "{\"s\":\"a\u{10000}\",\"rest\":\"07\"}";
    assert_eq!(data(&source, &input), expected);
    assert_eq!(data(&source, &input[..11]), "no match");
    let source = ended("type: strz\nencoding: UTF-32BE\ninclude: true");
    let input = [0, 0, 0, 0x61, 0, 1, 0, 0, 0, 0, 0, 0, 7];
    let expected = "{\"s\":\"a\u{10000}\\u0000\",\"rest\":\"07\"}";
    assert_eq!(data(&source, &input), expected);

    // A terminator that is not zero is one byte, wherever it stands.
    let line = ended("type: str\nterminator: 0x0a\nencoding: UTF-16LE");
    let input = [0x61, 0, 0x0a, 0, 0x62, 0];
    assert_eq!(data(&line, &input), r#"{"s":"a","rest":"006200"}"#);
    let input = [0x61, 0x0a, 0x0a, 0];
    let expected = r#"{"s":{"encoding":"UTF-16LE","bytes":"61"},"rest":"0a00"}"#;
    assert_eq!(data(&line, &input), expected);
    // A zero ends bytes, and a string in an encoding of single bytes,
    // wherever it stands.
    let input = [0x61, 0, 0, 2];
    assert_eq!(
        data(&ended("terminator: 0"), &input),
        r#"{"s":"61","rest":"0002"}"#
    );
    for encoding in ["ASCII", "UTF-8", "ISO-8859-1", "UTF-16"] {
        let source = ended(&format!("type: strz\nencoding: {encoding}"));
        let found = data(&source, &input);
        assert!(found.ends_with(r#","rest":"0002"}"#), "{encoding}: {found}");
    }
    // The encoding of the type is that of a string that names none.
    let source = "meta:\n  id: t\n  encoding: UTF-16LE\nseq:\n  - id: s\n    type: strz\n  \
        - id: rest\n    size-eos: true\n";
    let input = [0x61, 0, 0, 2, 0, 0, 7];
    assert_eq!(data(source, &input), r#"{"s":"aȀ","rest":"07"}"#);
    // What a field of a wide string is, for the data.
    let wide = |keys: &str| {
        let source = ended(&format!("type: strz\nsize: 4\n{keys}"));
        match &lowered(&source).fields[0].reading {
            Reading::Text { cut, .. } => *cut,
            other => panic!("{other:?}"),
        }
    };
    let ender = |width, included| {
        Some(Ender {
            byte: 0,
            width,
            included,
        })
    };
    let cut = |pad, terminator| Cut { pad, terminator };
    assert_eq!(wide("encoding: ASCII"), cut(None, ender(1, false)));
    assert_eq!(wide("encoding: utf-16be"), cut(None, ender(2, false)));
    assert_eq!(
        wide("encoding: UTF-32LE\ninclude: true\npad-right: 0x2b"),
        cut(Some(0x2b), ender(4, true))
    );
    let other = Some(Ender {
        byte: 0x0a,
        width: 1,
        included: false,
    });
    let source = ended("type: str\nsize: 4\nterminator: 0x0a\nencoding: UTF-16LE");
    let expected = Reading::Text {
        encoding: Some("UTF-16LE".into()),
        cut: cut(None, other),
    };
    assert_eq!(lowered(&source).fields[0].reading, expected);
}

#[test]
fn a_wide_string_in_counted_bytes_is_cut_at_its_zero_then_at_its_padding() {
    let sized =
        |size: usize, keys: &str| format!("type: strz\nencoding: UTF-16LE\nsize: {size}\n{keys}");
    // Each line: the keys, the bytes, the value as the data gives it, a
    // constant, and whether the value is that constant.
    let raw = |hex: &str| format!("{{\"encoding\":\"UTF-16LE\",\"bytes\":\"{hex}\"}}");
    let text = |text: &str| format!("\"{text}\"");
    let cases: [(String, &[u8], String, &str, bool); 12] = [
        // The zero at an odd place is none: the one at 6 ends the value.
        (
            sized(10, ""),
            &[0x63, 0, 0, 2, 0x64, 0, 0, 0, 0xc0, 0xd8],
            text("cȀd"),
            "cȀd",
            true,
        ),
        (
            sized(10, "include: true"),
            &[0x63, 0, 0, 2, 0x64, 0, 0, 0, 0xc0, 0xd8],
            text("cȀd\\u0000"),
            "cȀd\\u0000",
            true,
        ),
        (
            sized(10, "include: true"),
            &[0x63, 0, 0, 2, 0x64, 0, 0, 0, 0xc0, 0xd8],
            text("cȀd\\u0000"),
            "cȀd",
            false,
        ),
        // No zero in nine bytes: the padding is taken off.
        (
            sized(9, "pad-right: 0x2b"),
            &[0x65, 0, 0, 2, 0x66, 0, 0x2b, 0x2b, 0x2b],
            text("eȀf"),
            "eȀf",
            true,
        ),
        // A zero before the padding: the padding is not looked at.
        (
            sized(8, "pad-right: 0x2b"),
            &[0x65, 0, 0x2b, 0, 0, 0, 0x2b, 0x2b],
            text("e+"),
            "e+",
            true,
        ),
        (
            sized(8, "pad-right: 0x2b"),
            &[0x65, 0, 0x2b, 0x2b, 0, 0, 0x2b, 0x2b],
            text("e\u{2b2b}"),
            "e",
            false,
        ),
        // Padding of zeros: two of them at an even place are a terminator.
        (
            sized(4, "pad-right: 0"),
            &[0x61, 0, 0, 0],
            text("a"),
            "a",
            true,
        ),
        (
            sized(6, "pad-right: 0"),
            &[0x61, 0, 0, 0, 0, 0],
            text("a"),
            "a",
            true,
        ),
        (
            sized(6, "pad-right: 0\ninclude: true"),
            &[0x61, 0, 0, 0, 0, 0],
            text("a\\u0000"),
            "a\\u0000",
            true,
        ),
        // One of them is none, and is not taken off as padding: it may be
        // the zero byte of the last character.
        (
            sized(3, "pad-right: 0"),
            &[0x61, 0, 0],
            raw("610000"),
            "a",
            false,
        ),
        (sized(2, "pad-right: 0"), &[0x61, 0], text("a"), "a", true),
        (
            sized(3, "pad-right: 0"),
            &[0x61, 0x61, 0],
            raw("616100"),
            "\u{6161}",
            false,
        ),
    ];
    for (keys, input, expected, constant, same) in cases {
        let found = value(&keys, input, &format!("\"{constant}\""));
        assert_eq!(found, (expected, same), "{keys} {input:?}");
    }
}

/// The value of a string whose terminator is a zero of `width` bytes, as
/// Kaitai's test suite shows it. Zeros are not taken off as padding: they
/// are what ends the string.
fn wide_value_of(bytes: &[u8], pad: Option<u8>, included: bool, width: usize) -> Vec<u8> {
    let mut at = 0;
    while at + width <= bytes.len() {
        if bytes[at..at + width].iter().all(|byte| *byte == 0) {
            return bytes[..at + usize::from(included) * width].to_vec();
        }
        at += width;
    }
    let pad = pad.filter(|pad| *pad != 0);
    let padding = bytes.iter().rev().take_while(|byte| Some(**byte) == pad);
    bytes[..bytes.len() - padding.count()].to_vec()
}

#[test]
fn the_data_and_the_plan_give_one_value_of_a_wide_string_whatever_the_bytes() {
    let letters = [0x61, 0, 0x2b];
    // Every string of one or two code units over these bytes.
    let units = words(&letters, 2)[4..].to_vec();
    let mut constants = units.clone();
    for first in &units {
        constants.extend(units.iter().map(|next| [&first[..], &next[..]].concat()));
    }
    let inputs = words(&letters, 6);
    assert_eq!((constants.len(), inputs.len()), (90, 1093));
    let escaped = |bytes: &[u8]| -> String {
        let (units, _) = bytes.as_chunks::<2>();
        let unit = |unit: &[u8; 2]| format!("\\u{:04x}", u16::from_le_bytes(*unit));
        units.iter().map(unit).collect()
    };
    for pad in [None, Some(0x2b), Some(0)] {
        for included in [false, true] {
            let mut source = described(
                "seq:\n  - id: len\n    type: u1\n  - id: x\n    type: strz\n    encoding: UTF-16LE\n    size: len\n",
            );
            if let Some(pad) = pad {
                source.push_str(&format!("    pad-right: {pad}\n"));
            }
            source.push_str(&format!("    include: {included}\n"));
            source.push_str("  - id: is\n    type:\n      switch-on: x\n      cases:\n");
            for (at, constant) in constants.iter().enumerate() {
                source.push_str(&format!("        '\"{}\"': c{at}\n", escaped(constant)));
            }
            source.push_str("types:\n");
            for at in 0..constants.len() {
                source.push_str(&format!(
                    "  c{at}:\n    seq:\n      - id: c{at}\n        size: 0\n"
                ));
            }
            let lowered = lowered(&source);
            for input in &inputs {
                let value = wide_value_of(input, pad, included, 2);
                // Whole code units over these bytes are always text.
                let x = match value.len() % 2 {
                    0 => {
                        let (units, _) = value.as_chunks::<2>();
                        let text: String =
                            char::decode_utf16(units.iter().map(|unit| u16::from_le_bytes(*unit)))
                                .map(|c| match c.unwrap() {
                                    '\0' => "\\u0000".to_string(),
                                    c => c.to_string(),
                                })
                                .collect();
                        format!("\"{text}\"")
                    }
                    _ => format!("{{\"encoding\":\"UTF-16LE\",\"bytes\":{}}}", hex(&value)),
                };
                let mut expected = format!("{{\"len\":{},\"x\":{x}", input.len());
                if let Some(at) = constants.iter().position(|constant| *constant == value) {
                    expected.push_str(&format!(",\"is\":{{\"c{at}\":\"\"}}"));
                }
                expected.push('}');
                let bytes = [&[input.len() as u8], &input[..], b"rest"].concat();
                let found = data_of(&lowered, &bytes);
                assert_eq!(found, expected, "{input:?} {pad:?} {included}");
            }
        }
    }
}

#[test]
fn a_wide_string_up_to_its_zero_is_compared_with_a_constant() {
    let is = |keys: &str, constant: &str, input: &[u8]| {
        let keys = format!("type: strz\n{keys}");
        value(&keys, input, &format!("\"{constant}\"")).1
    };
    let little = [0x61, 0, 0, 2, 0, 0, 0x62, 0];
    assert!(is("encoding: UTF-16LE", "aȀ", &little));
    assert!(!is("encoding: UTF-16LE", "a", &little));
    assert!(!is("encoding: UTF-16LE", "aȀb", &little));
    assert!(!is("encoding: UTF-16LE", "aȀ\\u0000", &little));
    assert!(is(
        "encoding: UTF-16LE\ninclude: true",
        "aȀ\\u0000",
        &little
    ));
    assert!(!is("encoding: UTF-16LE\ninclude: true", "aȀ", &little));
    assert!(is("encoding: UTF-16LE\nconsume: false", "aȀ", &little));
    let big = [0, 0x61, 2, 0, 0, 0, 0, 0x62];
    assert!(is("encoding: UTF-16BE", "aȀ", &big));
    assert!(!is("encoding: UTF-16BE", "aȀ", &little));
    // To the end of a stream that has no zero.
    let open = "encoding: UTF-16LE\neos-error: false";
    assert!(is(open, "aȀ", &little[..4]));
    assert!(!is(open, "aȀ", &little[..5]));
    assert!(is(open, "aȀ", &little));
    assert!(is(open, "", &[]));
}

/// The types the structures below are of: `run` takes all of its stream,
/// `pair` two bytes of it, and `framed` says what its stream is.
const TYPES: &str = "
types:
  run:
    seq:
      - id: all
        size-eos: true
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
  framed:
    seq:
      - id: len
        type: u1
      - id: body
        size: _io.size - 2
      - id: at
        size: 0
        if: _io.pos == len
      - id: last
        type: u1
    instances:
      first:
        pos: 0
        type: u1
";

/// A structure `s` with these keys, then what is left of the stream.
fn held(keys: &str) -> String {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    described(&format!(
        "seq:\n  - id: s\n{keys}  - id: rest\n    size-eos: true{TYPES}"
    ))
}

#[test]
fn a_structure_is_read_up_to_a_terminator() {
    let source = described(&format!(
        "
seq:
  - id: first
    type: run
    terminator: 0x2c
  - id: second
    type: run
    terminator: 0x3b
    consume: false
  - id: mark
    type: u1
  - id: third
    type: run
    terminator: 0x2e
    include: true
  - id: rest
    size-eos: true{TYPES}"
    ));
    let found = lowered(&source);
    // The field is the stream of the structure: the bytes before the
    // terminator, and the terminator when it is part of them.
    let expected = "t/first 0..2, t::run/all 0..2, t/second 3..5, t::run/all 3..5, \
        t/mark 5..6, t/third 6..9, t::run/all 6..9, t/rest 9..11";
    assert_eq!(spans(&found, b"ab,cd;ef.gh"), expected);
    let expected = concat!(
        r#"{"first":{"all":"6162"},"second":{"all":"6364"},"mark":59,"#,
        r#""third":{"all":"65662e"},"rest":"6768"}"#
    );
    assert_eq!(data_of(&found, b"ab,cd;ef.gh"), expected);
    // A terminator at once: the structure has no bytes.
    let expected = concat!(
        r#"{"first":{"all":""},"second":{"all":""},"mark":59,"#,
        r#""third":{"all":"2e"},"rest":""}"#
    );
    assert_eq!(data_of(&found, b",;."), expected);
    // Only the first terminator counts, and each field has its own.
    let expected = concat!(
        r#"{"first":{"all":"3b2e"},"second":{"all":"2c"},"mark":59,"#,
        r#""third":{"all":"3b2c2e"},"rest":"2e"}"#
    );
    assert_eq!(data_of(&found, b";.,,;;,.."), expected);
    // A stream that ends before a terminator is an error.
    let short: [&[u8]; 5] = [b"", b"ab", b"ab,cd", b"ab,cd;", b"ab,cd;ef"];
    for input in short {
        assert_eq!(data_of(&found, input), "no match", "{input:?}");
    }
}

#[test]
fn a_structure_up_to_a_terminator_may_end_with_its_stream() {
    let open = "type: run\nterminator: 0x2c\neos-error: false";
    let cases = [
        // The keys, then the data of `ab,cd`, of `ab` and of nothing.
        (
            "",
            r#"{"s":{"all":"6162"},"rest":"6364"}"#,
            r#"{"s":{"all":"6162"},"rest":""}"#,
            r#"{"s":{"all":""},"rest":""}"#,
        ),
        (
            "\nconsume: false",
            r#"{"s":{"all":"6162"},"rest":"2c6364"}"#,
            r#"{"s":{"all":"6162"},"rest":""}"#,
            r#"{"s":{"all":""},"rest":""}"#,
        ),
        (
            "\ninclude: true",
            r#"{"s":{"all":"61622c"},"rest":"6364"}"#,
            r#"{"s":{"all":"6162"},"rest":""}"#,
            r#"{"s":{"all":""},"rest":""}"#,
        ),
    ];
    for (keys, ended, unended, empty) in cases {
        let source = held(&format!("{open}{keys}"));
        assert_eq!(data(&source, b"ab,cd"), ended, "{keys}");
        assert_eq!(data(&source, b"ab"), unended, "{keys}");
        assert_eq!(data(&source, b""), empty, "{keys}");
        // Without `eos-error: false` the same stream is an error.
        let source = held(&format!("type: run\nterminator: 0x2c{keys}"));
        assert_eq!(data(&source, b"ab,cd"), ended, "{keys}");
        assert_eq!(data(&source, b"ab"), "no match", "{keys}");
    }
}

#[test]
fn the_bytes_before_a_terminator_are_the_stream_of_the_structure() {
    // A structure need not fill them, and must fit in them.
    let pair = held("type: pair\nterminator: 0x2c");
    let found = lowered(&pair);
    let expected = "t/s 0..3, t::pair/a 0..1, t::pair/b 1..2, t/rest 4..5";
    assert_eq!(spans(&found, b"abc,7"), expected);
    assert_eq!(
        data_of(&found, b"abc,7"),
        r#"{"s":{"a":97,"b":98},"rest":"37"}"#
    );
    assert_eq!(
        data_of(&found, b"ab,7"),
        r#"{"s":{"a":97,"b":98},"rest":"37"}"#
    );
    assert_eq!(data_of(&found, b"a,7"), "no match");
    assert_eq!(data_of(&found, b",ab7"), "no match");
    // The terminator is looked for before the structure is read: a byte
    // of the structure that is the terminator ends it.
    assert_eq!(data_of(&found, b"a,b,7"), "no match");
    // With the terminator, the structure has one byte more.
    let kept = held("type: pair\nterminator: 0x2c\ninclude: true");
    assert_eq!(data(&kept, b"a,7"), r#"{"s":{"a":97,"b":44},"rest":"37"}"#);

    // Its size, its positions and its end are those of these bytes.
    let framed = held("type: framed\nterminator: 0x2c");
    let found = lowered(&framed);
    let input = b"\x04abc!,7";
    let expected = "t/s 0..5, t::framed/len 0..1, t::framed/body 1..4, t::framed/at 4..4, \
        t::framed/last 4..5, t::framed/first 0..1, t/rest 6..7";
    assert_eq!(spans(&found, input), expected);
    let expected = concat!(
        r#"{"s":{"len":4,"body":"616263","at":"","last":33,"first":4},"#,
        r#""rest":"37"}"#
    );
    assert_eq!(data_of(&found, input), expected);
    // The same structure after two other bytes: nothing of it changes.
    let later = described(&format!(
        "seq:\n  - id: skipped\n    size: 2\n  - id: s\n    type: framed\n    terminator: 0x2c{TYPES}"
    ));
    let expected =
        r#"{"skipped":"7878","s":{"len":4,"body":"616263","at":"","last":33,"first":4}}"#;
    assert_eq!(data(&later, b"xx\x04abc!,7"), expected);
    // A value of the structure is known after it.
    let sized = described(&format!(
        "seq:\n  - id: s\n    type: pair\n    terminator: 0x2c\n  - id: next\n    size: s.a - 0x30\n  - id: is\n    size: 0\n    if: s.b == 0x62{TYPES}"
    ));
    assert_eq!(
        data(&sized, b"2b,xyz"),
        r#"{"s":{"a":50,"b":98},"next":"7879","is":""}"#
    );
}

#[test]
fn structures_up_to_a_terminator_are_repeated() {
    // To the end of the stream, each with its terminator.
    let all = described(&format!(
        "seq:\n  - id: s\n    type: run\n    terminator: 0x2e\n    include: true\n    repeat: eos{TYPES}"
    ));
    let found = lowered(&all);
    let expected = "t/s 0..7, t/s 0..3, t::run/all 0..3, t/s 3..4, t::run/all 3..4, \
        t/s 4..7, t::run/all 4..7";
    assert_eq!(spans(&found, b"ab..cd."), expected);
    let expected = r#"{"s":[{"all":"61622e"},{"all":"2e"},{"all":"63642e"}]}"#;
    assert_eq!(data_of(&found, b"ab..cd."), expected);
    assert_eq!(data_of(&found, b"ab..cd"), "no match");
    // A number of times, the terminator passed over.
    let twice = described(&format!(
        "seq:\n  - id: s\n    type: pair\n    terminator: 0x2e\n    repeat: expr\n    repeat-expr: 2\n  - id: rest\n    size-eos: true{TYPES}"
    ));
    let expected = r#"{"s":[{"a":97,"b":98},{"a":99,"b":100}],"rest":"65"}"#;
    assert_eq!(data(&twice, b"ab.cdx.e"), expected);
    // Until a value of the structure.
    let until = described(&format!(
        "seq:\n  - id: s\n    type: pair\n    terminator: 0x2e\n    repeat: until\n    repeat-until: _.a == 0x63\n  - id: rest\n    size-eos: true{TYPES}"
    ));
    assert_eq!(data(&until, b"ab.cdx.e"), expected);
    // One of several types, each up to the terminator.
    let either = described(&format!(
        "seq:\n  - id: kind\n    type: u1\n  - id: s\n    terminator: 0x2e\n    type:\n      switch-on: kind\n      cases:\n        1: pair\n        2: run\n  - id: rest\n    size-eos: true{TYPES}"
    ));
    assert_eq!(
        data(&either, b"\x01abc.d"),
        r#"{"kind":1,"s":{"a":97,"b":98},"rest":"64"}"#
    );
    assert_eq!(
        data(&either, b"\x02abc.d"),
        r#"{"kind":2,"s":{"all":"616263"},"rest":"64"}"#
    );
    // No type for the number: the bytes up to the terminator stay bytes.
    assert_eq!(
        data(&either, b"\x03abc.d"),
        r#"{"kind":3,"s":"616263","rest":"64"}"#
    );
}

#[test]
fn a_structure_in_counted_bytes_is_read_in_their_value() {
    // The cases of bytes: the keys of six bytes, the bytes, their value.
    let cases: [(&str, &[u8], &[u8]); 12] = [
        ("pad-right: 0x2e", b"ab....", b"ab"),
        ("pad-right: 0x2e", b"a.b...", b"a.b"),
        ("pad-right: 0x2e", b"......", b""),
        ("pad-right: 0x2e", b"abcdef", b"abcdef"),
        ("terminator: 0x2e", b"ab.c.d", b"ab"),
        ("terminator: 0x2e\ninclude: true", b"ab.c.d", b"ab."),
        ("terminator: 0x2e", b"abcdef", b"abcdef"),
        ("terminator: 0x2e\npad-right: 0x2e", b"ab....", b"ab"),
        (
            "terminator: 0x2e\ninclude: true\npad-right: 0x2e",
            b"ab....",
            b"ab.",
        ),
        ("terminator: 0x3b\npad-right: 0x2e", b"ab..;.", b"ab.."),
        (
            "terminator: 0x3b\ninclude: true\npad-right: 0x2e",
            b"ab..;.",
            b"ab..;",
        ),
        ("terminator: 0x3b\npad-right: 0x2e", b"ab.c..", b"ab.c"),
    ];
    for (keys, input, expected) in cases {
        let source = held(&format!("type: run\nsize: 6\n{keys}"));
        let found = lowered(&source);
        let input = [input, &b"7"[..]].concat();
        // The field is the bytes counted, whatever their value is.
        let spans = spans(&found, &input);
        let end = expected.len();
        let fields = format!("t/s 0..6, t::run/all 0..{end}, t/rest 6..7");
        assert_eq!(spans, fields, "{keys} {input:?}");
        let data = format!("{{\"s\":{{\"all\":{}}},\"rest\":\"37\"}}", hex(expected));
        assert_eq!(data_of(&found, &input), data, "{keys} {input:?}");
    }
    // Fewer bytes than counted, and a structure that does not fit in the
    // value.
    let source = held("type: run\nsize: 6\npad-right: 0x2e");
    assert_eq!(data(&source, b"ab..."), "no match");
    let pair = held("type: pair\nsize: 6\npad-right: 0x2e");
    assert_eq!(
        data(&pair, b"ab....7"),
        r#"{"s":{"a":97,"b":98},"rest":"37"}"#
    );
    assert_eq!(
        data(&pair, b"abc...7"),
        r#"{"s":{"a":97,"b":98},"rest":"37"}"#
    );
    assert_eq!(data(&pair, b"a.....7"), "no match");
    let pair = held("type: pair\nsize: 6\nterminator: 0x2e");
    assert_eq!(
        data(&pair, b"ab.cde7"),
        r#"{"s":{"a":97,"b":98},"rest":"37"}"#
    );
    assert_eq!(data(&pair, b"a.bcde7"), "no match");
    // Its stream is the value: its size is not that of the bytes counted.
    let framed = held("type: framed\nsize: 8\nterminator: 0x3b\npad-right: 0x2e");
    let expected = concat!(
        r#"{"s":{"len":4,"body":"616263","at":"","last":33,"first":4},"#,
        r#""rest":"37"}"#
    );
    assert_eq!(data(&framed, b"\x04abc!...7"), expected);
    assert_eq!(data(&framed, b"\x04abc!;..7"), expected);
    // To the end of the stream, and of a size that is read.
    let to_end = described(&format!(
        "seq:\n  - id: len\n    type: u1\n  - id: s\n    type: run\n    size: len\n    pad-right: 0x2e\n  - id: t\n    type: run\n    size-eos: true\n    terminator: 0x3b{TYPES}"
    ));
    assert_eq!(
        data(&to_end, b"\x03a..b;c"),
        r#"{"len":3,"s":{"all":"61"},"t":{"all":"62"}}"#
    );
}

#[test]
fn a_structure_and_bytes_are_cut_alike_whatever_the_bytes() {
    let letters = *b"a. ";
    let inputs = words(&letters, 5);
    assert_eq!(inputs.len(), 364);
    for pad in [None, Some(b'.'), Some(b' ')] {
        for ender in [None, Some((b'.', false)), Some((b'.', true))] {
            let mut keys = String::from("    size: len\n");
            if let Some(pad) = pad {
                keys.push_str(&format!("    pad-right: {pad}\n"));
            }
            if let Some((ender, include)) = ender {
                keys.push_str(&format!(
                    "    terminator: {ender}\n    include: {include}\n"
                ));
            }
            // A structure in counted bytes, and one up to the terminator
            // read from the same place.
            let mut source = described(&format!(
                "seq:\n  - id: len\n    type: u1\n  - id: s\n    type: run\n{keys}"
            ));
            if let Some((ender, include)) = ender {
                source.push_str(&format!(
                    "instances:\n  again:\n    pos: 1\n    type: run\n    terminator: {ender}\n    include: {include}\n    eos-error: false\n"
                ));
            }
            source.push_str(TYPES.trim_start_matches('\n'));
            let lowered = lowered(&source);
            for input in &inputs {
                let value = value_of(input, pad, ender);
                let mut expected = format!(
                    "{{\"len\":{},\"s\":{{\"all\":{}}}",
                    input.len(),
                    hex(&value)
                );
                if ender.is_some() {
                    let unpadded = value_of(input, None, ender);
                    expected.push_str(&format!(",\"again\":{{\"all\":{}}}", hex(&unpadded)));
                }
                expected.push('}');
                let bytes = [&[input.len() as u8], &input[..]].concat();
                let found = data_of(&lowered, &bytes);
                assert_eq!(found, expected, "{input:?} {pad:?} {ender:?}");
            }
        }
    }
}

#[test]
fn a_terminator_kept_and_not_consumed_is_read_again() {
    // What a `terminator` of zero ends has it, and what follows starts at
    // it: bytes, a structure, and a string, whose zero may be wide.
    for (keys, value) in [
        ("", "\"6100\""),
        ("type: run\n", "{\"all\":\"6100\"}"),
        ("type: strz\n", "\"a\\u0000\""),
    ] {
        let source = ended(&format!(
            "{keys}terminator: 0\ninclude: true\nconsume: false"
        )) + TYPES;
        let found = lowered(&source);
        let expected = format!("{{\"s\":{value},\"rest\":\"0062\"}}");
        assert_eq!(data_of(&found, &[0x61, 0, 0x62]), expected, "{keys}");
        let read = spans(&found, &[0x61, 0, 0x62]);
        assert!(read.starts_with("t/s 0..2"), "{keys}: {read}");
        assert!(read.ends_with("t/rest 1..3"), "{keys}: {read}");
        assert_eq!(data_of(&found, &[0x61, 0x62]), "no match", "{keys}");
    }
    let wide = ended("type: strz\nencoding: UTF-16LE\ninclude: true\nconsume: false");
    let input = [0x61, 0, 0, 2, 0, 0, 7];
    assert_eq!(spans(&lowered(&wide), &input), "t/s 0..6, t/rest 4..7");
}

#[test]
fn the_stream_of_a_cut_structure_is_its_value_for_the_structure_above() {
    // The size of the stream of `s`, and an instance read in it.
    let above = |keys: &str| {
        let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
        described(&format!(
            "seq:\n  - id: s\n    type: run\n{keys}  - id: n\n    size: s._io.size\n\
             instances:\n  far:\n    io: s._io\n    pos: 1\n    size-eos: true{TYPES}"
        ))
    };
    let input = b"abc...xyzuvw";
    let cases = [
        (
            "size: 6\npad-right: 0x2e",
            "t/s 0..6, t::run/all 0..3, t/n 6..9, t/far 1..3",
            r#"{"s":{"all":"616263"},"n":"78797a","far":"6263"}"#,
        ),
        (
            "size: 6\nterminator: 0x2e\ninclude: true",
            "t/s 0..6, t::run/all 0..4, t/n 6..10, t/far 1..4",
            r#"{"s":{"all":"6162632e"},"n":"78797a75","far":"62632e"}"#,
        ),
        (
            "terminator: 0x2e",
            "t/s 0..3, t::run/all 0..3, t/n 4..7, t/far 1..3",
            r#"{"s":{"all":"616263"},"n":"2e2e78","far":"6263"}"#,
        ),
        (
            "terminator: 0x2e\ninclude: true",
            "t/s 0..4, t::run/all 0..4, t/n 4..8, t/far 1..4",
            r#"{"s":{"all":"6162632e"},"n":"2e2e7879","far":"62632e"}"#,
        ),
    ];
    for (keys, fields, expected) in cases {
        let found = lowered(&above(keys));
        assert_eq!(spans(&found, input), fields, "{keys}");
        assert_eq!(data_of(&found, input), expected, "{keys}");
    }
}

#[test]
fn what_a_cut_structure_holds_is_compared_with_a_constant() {
    // The bytes of the structure go to the end of its stream: where that
    // is decides what they are compared with.
    let source = |keys: &str, constant: &str| {
        let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
        described(&format!(
            "seq:\n  - id: s\n    type: run\n{keys}  - id: same\n    size: 0\n    \
             if: 's.all == {constant}'{TYPES}"
        ))
    };
    let same = |keys: &str, constant: &[u8], input: &[u8]| {
        let found = data(&source(keys, &list(constant)), input);
        assert_ne!(found, "no match", "{keys}");
        found.contains(r#""same":"""#)
    };
    let padded = "size: 6\npad-right: 0x2e";
    assert!(same(padded, b"ab", b"ab...."));
    assert!(!same(padded, b"ab....", b"ab...."));
    assert!(!same(padded, b"ab", b"ab...c"));
    assert!(same(padded, b"ab...c", b"ab...c"));
    let ended = "size: 6\nterminator: 0x2e";
    assert!(same(ended, b"ab", b"ab.c.d"));
    assert!(!same(ended, b"ab.", b"ab.c.d"));
    assert!(same(&format!("{ended}\ninclude: true"), b"ab.", b"ab.c.d"));
    let both = "size: 6\nterminator: 0x2e\ninclude: true\npad-right: 0x2e";
    assert!(same(both, b"ab.", b"ab...."));
    assert!(!same(both, b"ab", b"ab...."));
    let open = "terminator: 0x2e";
    assert!(same(open, b"ab", b"ab.c.d"));
    assert!(!same(open, b"ab.c", b"ab.c.d"));
    assert!(same(&format!("{open}\ninclude: true"), b"ab.", b"ab.c.d"));
}
