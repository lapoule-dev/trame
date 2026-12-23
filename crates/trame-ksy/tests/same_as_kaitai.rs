//! Where a description says in Kaitai Struct what it did not say here: what
//! each construct gives was worked out from the compiler of Kaitai and from
//! its runtimes, with bytes small enough to be read by hand.

use trame_core::model::{Type, What};
use trame_ksy::import::import;

#[track_caller]
fn read(source: &str) -> Type {
    import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// The construct that is refused, and its line.
#[track_caller]
fn refused(source: &str) -> (String, usize) {
    let error = import(source).expect_err(source);
    (error.construct, error.line)
}

/// A description whose only field has these keys.
fn field(keys: &str) -> String {
    format!("meta: {{id: t, encoding: ASCII}}\nseq:\n  - {{id: a, {keys}}}\ntypes: {{u: {{}}}}\n")
}

#[test]
fn fixed_bytes_are_those_that_each_item_writes() {
    let bytes = |written: &str| {
        let attr = read(&field(&format!("contents: {written}"))).seq.remove(0);
        match attr.what {
            What::Magic(bytes) => bytes,
            what => panic!("{written}: {what:?}"),
        }
    };
    for (written, expected) in [
        // A number between quotes is a byte, in base ten or sixteen.
        ("['65']", &b"A"[..]),
        ("['7', '007', '-1', '0x41', '0xfF']", b"\x07\x07\xffA\xff"),
        // Anything else is a text.
        (
            "['+5', '0X41', '0x', '-0x1', '6 5', '65a', '-', '']",
            b"+50X410x-0x16 565a-",
        ),
        ("[0o17, 0X1f]", b"0o170X1f"),
        // The numbers of YAML, with no quotes.
        ("[0b101, 010, 1:30, 0x_41]", b"\x05\x08\x5aA"),
        // A text that stands alone is no byte.
        ("'65'", b"65"),
        ("'0x41'", b"0x41"),
        ("3DI", b"3DI"),
        ("''", b""),
        ("[]", b""),
    ] {
        assert_eq!(bytes(written), expected, "{written}");
    }
}

#[test]
fn fixed_bytes_that_are_no_text_and_no_byte_are_refused() {
    for written in [
        // Alone, YAML gives a number, a boolean or nothing, and no text.
        "65",
        "0x41",
        "1.5",
        "02.10",
        "true",
        "no",
        "~",
        "",
        // In a sequence, all but a number that is a byte.
        "['256']",
        "['-129']",
        "['0x100']",
        "['99999999999999999999999999999999999999999']",
        "[256]",
        "[1.5]",
        "[true]",
        "[~]",
        "[[1]]",
        "[{a: 1}]",
        "{a: 1}",
    ] {
        let (construct, line) = refused(&field(&format!("contents: {written}")));
        assert_eq!(
            (construct.as_str(), line),
            ("attr/contents", 3),
            "{written}"
        );
    }
}
