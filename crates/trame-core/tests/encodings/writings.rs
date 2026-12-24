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

#[test]
fn a_text_has_a_writing_for_each_order_where_the_name_says_none() {
    let marks = |name: &str, text: &str| {
        let all = writings(name, text, 3).unwrap();
        assert_eq!(writings(name, text, all.len() - 1), None, "{name} {text}");
        for written in &all {
            let encoding = Encoding::named(name).unwrap();
            assert_eq!(encoding.decode(written).as_deref(), Some(text), "{name}");
        }
        all
    };
    let expected: [&[u8]; 3] = [
        &[0xff, 0xfe, 0x61, 0, 0xac, 0x20],
        &[0xfe, 0xff, 0, 0x61, 0x20, 0xac],
        &[0, 0x61, 0x20, 0xac],
    ];
    assert_eq!(marks("UTF-16", "a€"), expected);
    let expected: [&[u8]; 3] = [
        &[0xff, 0xfe, 0, 0, 0x61, 0, 0, 0],
        &[0, 0, 0xfe, 0xff, 0, 0, 0, 0x61],
        &[0, 0, 0, 0x61],
    ];
    assert_eq!(marks("UTF-32", "a"), expected);
    // No text: a mark alone, or nothing.
    let expected: [&[u8]; 3] = [&[0xff, 0xfe], &[0xfe, 0xff], &[]];
    assert_eq!(marks("UTF-16", ""), expected);
    // A text that starts as a mark does is read as one without it, unless
    // there is one before it: U+FEFF in either order, U+FFFE in the other.
    let expected: [&[u8]; 2] = [&[0xff, 0xfe, 0xff, 0xfe], &[0xfe, 0xff, 0xfe, 0xff]];
    assert_eq!(marks("UTF-16", "\u{feff}"), expected);
    let expected: [&[u8]; 2] = [&[0xff, 0xfe, 0xfe, 0xff], &[0xfe, 0xff, 0xff, 0xfe]];
    assert_eq!(marks("UTF-16", "\u{fffe}"), expected);
}
