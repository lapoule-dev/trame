//! UTF-16 and UTF-32: the order that a name says, and the one that a mark
//! at the start says when the name says none.
//!
//! What each of these bytes is was asked of Python 3.13
//! (`bytes.fromhex(h).decode(name)`), of Java 21 and of Perl 5.38. Where
//! they do not agree, what is taken is said beside it.

use trame_core::encoding::Encoding;

/// The bytes that these digits write.
fn hex(digits: &str) -> Vec<u8> {
    let (pairs, _) = digits.as_bytes().as_chunks::<2>();
    let byte = |pair: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16);
    pairs.iter().map(|pair| byte(pair).unwrap()).collect()
}

/// The text of bytes in the encoding of this name.
fn text(name: &str, digits: &str) -> Option<String> {
    Encoding::named(name).unwrap().decode(&hex(digits))
}

/// The bytes of a text in the encoding of this name.
fn bytes(name: &str, text: &str) -> Option<Vec<u8>> {
    Encoding::named(name).unwrap().encode(text)
}

#[test]
fn a_character_is_four_bytes_in_utf_32() {
    for (name, digits, expected) in [
        ("UTF-32LE", "", Some("")),
        ("UTF-32LE", "61000000ac20000000f60100", Some("a€😀")),
        ("UTF-32BE", "00000061000020ac0001f600", Some("a€😀")),
        ("UTF-32LE", "ffff1000", Some("\u{10ffff}")),
        ("UTF-32BE", "0010ffff", Some("\u{10ffff}")),
        // Above the last character, and the halves of a pair of UTF-16.
        ("UTF-32LE", "00001100", None),
        ("UTF-32BE", "00110000", None),
        ("UTF-32LE", "00d80000", None),
        ("UTF-32BE", "0000dfff", None),
        ("UTF-32LE", "3dd8000000de0000", None),
        ("UTF-32LE", "61000001", None),
        // Bytes that are not four by four.
        ("UTF-32LE", "61", None),
        ("UTF-32LE", "610000", None),
        ("UTF-32BE", "0000006100", None),
        ("UTF-32BE", "00000061000000", None),
    ] {
        assert_eq!(text(name, digits).as_deref(), expected, "{name} {digits}");
        if let Some(expected) = expected {
            assert_eq!(bytes(name, expected), Some(hex(digits)), "{name}");
        }
    }
}

#[test]
fn a_mark_is_a_character_where_the_name_says_the_order() {
    // Java alone takes the mark off in UTF-32, and leaves it in UTF-16.
    for (name, digits, expected) in [
        ("UTF-16LE", "fffe6100", "\u{feff}a"),
        ("UTF-16BE", "feff0061", "\u{feff}a"),
        ("UTF-16BE", "fffe0061", "\u{fffe}a"),
        ("UTF-32LE", "fffe000061000000", "\u{feff}a"),
        ("UTF-32BE", "0000feff00000061", "\u{feff}a"),
    ] {
        assert_eq!(text(name, digits).as_deref(), Some(expected), "{name}");
        assert_eq!(bytes(name, expected), Some(hex(digits)), "{name}");
    }
    // The mark of the other order is no character in UTF-32.
    assert_eq!(text("UTF-32BE", "fffe000000000061"), None);
}

#[test]
fn a_mark_says_the_order_where_the_name_does_not_and_is_not_text() {
    for (name, digits, expected) in [
        ("UTF-16", "fffe6100ac20", Some("a€")),
        ("UTF-16", "feff006120ac", Some("a€")),
        ("UTF-16", "fffe3dd800de", Some("😀")),
        ("UTF-16", "feffd83dde00", Some("😀")),
        ("UTF-32", "fffe00006100000000f60100", Some("a😀")),
        ("UTF-32", "0000feff000000610001f600", Some("a😀")),
        // The mark alone, and nothing at all.
        ("UTF-16", "feff", Some("")),
        ("UTF-16", "fffe", Some("")),
        ("UTF-16", "", Some("")),
        ("UTF-32", "0000feff", Some("")),
        ("UTF-32", "fffe0000", Some("")),
        ("UTF-32", "", Some("")),
        // One mark is taken off, not two; the other one is a character.
        ("UTF-16", "fefffeff0061", Some("\u{feff}a")),
        ("UTF-16", "fffefffe6100", Some("\u{feff}a")),
        ("UTF-16", "fefffffe0061", Some("\u{fffe}a")),
        ("UTF-32", "0000feff0000feff00000061", Some("\u{feff}a")),
        // Not text in the order that the mark says.
        ("UTF-16", "fffe61", None),
        ("UTF-16", "feffd83d", None),
        ("UTF-16", "fe", None),
        ("UTF-16", "ff", None),
        ("UTF-32", "fffe00000000feff00000061", None),
        ("UTF-32", "0000fe", None),
        // The mark of UTF-16 is none in UTF-32.
        ("UTF-32", "fffe6100", None),
        // No mark: the high byte first, as in Java and in Perl. Python
        // takes the order of the machine.
        ("UTF-16", "0061", Some("a")),
        ("UTF-16", "6100", Some("愀")),
        ("UTF-32", "00000061", Some("a")),
        ("UTF-32", "61000000", None),
        // A mark further on is a character.
        ("UTF-16", "0061feff", Some("a\u{feff}")),
    ] {
        assert_eq!(text(name, digits).as_deref(), expected, "{name} {digits}");
    }
}

#[test]
fn nothing_is_written_where_the_name_does_not_say_the_order() {
    for name in ["UTF-16", "UTF-32"] {
        for text in ["", "a", "a€😀", "\u{feff}", "\u{feff}a"] {
            assert_eq!(bytes(name, text), None, "{name} {text:?}");
        }
    }
}
