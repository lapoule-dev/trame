//! Terminators and padding, lowered to plans, and the plans run on bytes by
//! the reference engine. The value of a field is said twice, by the data and
//! by what a plan compares with a constant: both are asked on the same
//! bytes.

use trame_core::json::json;
use trame_core::lower::{Cut, Lowered, Reading, lower};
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
        terminator: Some((0x2e, false)),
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
