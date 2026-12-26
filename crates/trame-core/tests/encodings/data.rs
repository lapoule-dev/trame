//! What the data says of a string: its text, or its bytes and the name of
//! the encoding when they are not text in it.

use trame_core::encoding::Charset;
use trame_core::json::json;
use trame_core::lower::{Cut, Ender, Field, Lowered, Reading};
use trame_core::plan::{Parsed, Plan, Span};

/// The JSON of one string that is all of these bytes, in an encoding named
/// as a description would name it.
fn written(encoding: Option<&str>, cut: Cut, input: &[u8]) -> String {
    let reading = Reading::Text {
        encoding: encoding.map(Charset::from),
        cut,
    };
    let lowered = Lowered {
        plan: Plan {
            rules: Vec::new(),
            fields: vec!["x".into()],
        },
        fields: vec![Field {
            name: "x".into(),
            reading,
            names: None,
            instance: None,
            unexplained: false,
        }],
        enums: Vec::new(),
        unread: Vec::new(),
        why_unread: Vec::new(),
        gathered: Default::default(),
    };
    let parsed = Parsed {
        end: input.len(),
        spans: vec![Span {
            start: 0,
            end: input.len() as u64,
            field: 0,
            inside: 0,
        }],
        streams: Vec::new(),
    };
    let json = json(&lowered, &parsed, input).unwrap();
    let value = json
        .strip_prefix("{\"x\":")
        .and_then(|rest| rest.strip_suffix('}'));
    value.unwrap_or_else(|| panic!("{json}")).to_string()
}

/// What ends a string at this byte, and the spaces before it that are not
/// part of it.
fn ended(byte: u8) -> Cut {
    let ender = Ender {
        byte,
        width: 1,
        included: false,
    };
    Cut {
        pad: Some(0x20),
        terminator: Some(ender),
    }
}

#[test]
fn the_data_holds_text_as_text_and_what_is_not_text_as_bytes_with_the_name_said() {
    let whole = Cut::default();
    for (name, cut, input, expected) in [
        ("SJIS", whole, &[0x82, 0xb1, 0x82, 0xf1][..], r#""こん""#),
        ("cp437", whole, &[0xb0, 0xb1, 0xb2], r#""░▒▓""#),
        // What a string of JSON cannot hold as it is.
        ("IBM437", whole, b"a\"\\\n\x01", r#""a\"\\\n\u0001""#),
        ("SJIS", whole, &[0x22, 0x5c, 0x82, 0xb1], r#""\"\\こ""#),
        // Not text: the bytes, and the name as it was said.
        (
            "Windows-1252",
            whole,
            &[0x31, 0x81],
            r#"{"encoding":"Windows-1252","bytes":"3181"}"#,
        ),
        (
            "sjis",
            whole,
            &[0x82, 0xb1, 0x82],
            r#"{"encoding":"sjis","bytes":"82b182"}"#,
        ),
        // What would be text in UTF-8.
        (
            "ASCII",
            whole,
            &[0x61, 0xc3, 0xa9],
            r#"{"encoding":"ASCII","bytes":"61c3a9"}"#,
        ),
        // An encoding that is not known, whatever its bytes.
        ("CP950", whole, b"a", r#"{"encoding":"CP950","bytes":"61"}"#),
        (
            "IBM437\\nx",
            whole,
            &[0xb0],
            r#"{"encoding":"IBM437\\nx","bytes":"b0"}"#,
        ),
        // The value is cut before it is decoded: a terminator, then
        // padding. A terminator that is the second byte of a pair cuts it.
        ("IBM437", ended(0), &[0xb0, 0, 0x98], r#""░""#),
        ("cp1251", ended(0), &[0xcf, 0x20, 0x20], r#""П""#),
        (
            "SJIS",
            ended(0x41),
            &[0x82, 0xb1, 0x83, 0x41, 0x61],
            r#"{"encoding":"SJIS","bytes":"82b183"}"#,
        ),
    ] {
        assert_eq!(
            written(Some(name), cut, input),
            expected,
            "{name} {input:x?}"
        );
    }
    let unnamed = r#"{"encoding":null,"bytes":"b0"}"#;
    assert_eq!(written(None, whole, &[0xb0]), unnamed);
}
