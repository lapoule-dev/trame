//! All the bytes that are a text: `Encoding::writings`.

use trame_core::encoding::Encoding;

/// The writings of a text in the encoding of this name, up to so many.
fn writings(name: &str, text: &str, most: usize) -> Option<Vec<Vec<u8>>> {
    Encoding::named(name).unwrap().writings(text, most)
}

#[test]
fn a_text_that_is_written_in_one_way_has_one_writing() {
    for (name, text) in [
        ("ASCII", "ab"),
        ("UTF-8", "é😀"),
        ("UTF-16LE", "é😀"),
        ("cp1252", "é€"),
        ("SJIS", "aｱ亜"),
        ("SJIS", ""),
    ] {
        let only = Encoding::named(name).unwrap().encode(text).unwrap();
        assert_eq!(writings(name, text, 1), Some(vec![only]), "{name} {text}");
        assert_eq!(writings(name, text, 0), None, "{name} {text}");
    }
    // None for a text that is not written, however long the rest is.
    for (name, text) in [("ASCII", "aé"), ("cp1252", "\u{81}"), ("SJIS", "∵∵∵é")] {
        assert_eq!(writings(name, text, 1), Some(Vec::new()), "{name} {text}");
    }
}

#[test]
fn a_text_has_a_writing_for_each_place_of_each_character() {
    let sjis = Encoding::named("SJIS").unwrap();
    let not = [[0x81, 0xca], [0xee, 0xf9], [0xfa, 0x54]];
    let one = [[0xee, 0xef], [0xfa, 0x40]];
    let found = writings("SJIS", "￢", 3).unwrap();
    assert_eq!(found, not.map(Vec::from));
    assert_eq!(writings("SJIS", "￢", 2), None);
    // Each of one with each of the other, and what is between them.
    let mut expected = Vec::new();
    for first in not {
        for second in one {
            expected.push([&first[..], b"a", &second[..]].concat());
        }
    }
    let found = writings("SJIS", "￢aⅰ", 6).unwrap();
    assert_eq!(found, expected);
    for written in found {
        assert_eq!(sjis.decode(&written).as_deref(), Some("￢aⅰ"));
    }
    assert_eq!(writings("SJIS", "￢aⅰ", 5), None);
    // A text of any length ends at the bound.
    assert_eq!(writings("SJIS", &"ⅰ".repeat(100_000), 64), None);
}
