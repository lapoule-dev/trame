//! The encodings in which a byte is a character: every byte of every one,
//! against what another tool says.
//!
//! `data/code-pages.txt` is what Perl gives (5.38, `Encode` 3.19): for
//! each encoding a line, its name, then for each of the 256 bytes the
//! number of its character, or `-` for a byte that is none. Python 3.13
//! gives the same file. It is written by:
//!
//! ```sh
//! perl -MEncode -e 'for my $n (@ARGV) { print $n; for my $b (0 .. 255) {
//!   my $o = chr $b; my $t = eval { decode($n, $o, Encode::FB_CROAK) };
//!   print defined $t ? sprintf " %04x", ord $t : " -" } print "\n" }' \
//!   iso-8859-{1,2,3,4,5,6,7,8,9,10,11,13,14,15,16} \
//!   cp125{0,1,2,3,4,5,6,7,8} cp437 cp866 koi8-r
//! ```

use std::collections::BTreeMap;

use trame_core::encoding::Encoding;

const PAGES: &str = include_str!("../data/code-pages.txt");

/// What the tool says: the name of each encoding, and its characters.
fn said() -> Vec<(&'static str, Vec<Option<char>>)> {
    let page = |line: &'static str| {
        let mut words = line.split(' ');
        let name = words.next().unwrap();
        let characters = words.map(|word| {
            let number = u32::from_str_radix(word, 16).ok()?;
            Some(char::from_u32(number).unwrap())
        });
        let characters: Vec<_> = characters.collect();
        assert_eq!(characters.len(), 256, "{name}");
        (name, characters)
    };
    PAGES.lines().map(page).collect()
}

/// The encoding of this name.
fn encoding(name: &str) -> Encoding {
    Encoding::named(name).unwrap_or_else(|| panic!("{name} is not known"))
}

#[test]
fn every_byte_of_every_page_is_the_character_that_another_tool_says() {
    let said = said();
    assert_eq!(said.len(), 15 + 9 + 3);
    let mut none = BTreeMap::new();
    for (name, characters) in &said {
        let encoding = encoding(name);
        for byte in 0..=u8::MAX {
            let expected = characters[usize::from(byte)];
            let found = encoding.decode(&[byte]);
            assert_eq!(found, expected.map(String::from), "{name} {byte:#04x}");
            // Wherever it stands.
            let expected = expected.map(|c| format!("a{c}z"));
            let found = encoding.decode(&[b'a', byte, b'z']);
            assert_eq!(found, expected, "{name} {byte:#04x}");
        }
        // The lower half is ASCII.
        let ascii: String = (0..0x80u8).map(char::from).collect();
        assert_eq!(encoding.decode(ascii.as_bytes()), Some(ascii), "{name}");
        let missing = characters.iter().filter(|c| c.is_none()).count();
        if missing > 0 {
            none.insert(*name, missing);
        }
    }
    // The tables that leave bytes without a character, and how many.
    let expected = [
        ("cp1250", 5),
        ("cp1251", 1),
        ("cp1252", 5),
        ("cp1253", 17),
        ("cp1254", 7),
        ("cp1255", 23),
        ("cp1257", 12),
        ("cp1258", 9),
        ("iso-8859-11", 8),
        ("iso-8859-3", 7),
        ("iso-8859-6", 45),
        ("iso-8859-7", 3),
        ("iso-8859-8", 36),
    ];
    assert_eq!(none, BTreeMap::from(expected));
}

#[test]
fn a_character_is_written_as_the_byte_that_is_this_character_and_no_other_is() {
    for (name, characters) in said() {
        let encoding = encoding(name);
        let mut bytes = BTreeMap::new();
        for (byte, c) in (0..=u8::MAX).zip(&characters) {
            if let Some(c) = c {
                assert_eq!(bytes.insert(*c, byte), None, "{name} {c:?} is there twice");
            }
        }
        // The last character of any of them is U+25A0.
        for c in ('\0'..='\u{2fff}').chain(['\u{e000}', '\u{ff61}', '\u{fffd}', '😀']) {
            let expected = bytes.get(&c).map(|byte| vec![*byte]);
            assert_eq!(encoding.encode(&c.to_string()), expected, "{name} {c:?}");
        }
        // All of them at once, there and back.
        let all: String = bytes.keys().collect();
        let written: Vec<u8> = bytes.values().copied().collect();
        assert_eq!(encoding.encode(&all), Some(written.clone()), "{name}");
        assert_eq!(encoding.decode(&written), Some(all), "{name}");
        // One character that has no byte, and the text has none.
        assert_eq!(encoding.encode("ab\u{fffd}"), None, "{name}");
        assert_eq!(encoding.encode(""), Some(Vec::new()), "{name}");
    }
}

#[test]
fn iso_8859_is_not_what_the_encoding_standard_says_under_its_names() {
    // The names of ISO-8859-1, 9 and 11 are there those of a page of
    // Windows, which has characters where ISO has controls. Every other
    // page is the same, but for the bytes that a table leaves undefined.
    let standard = |name: &str, byte: u8| {
        let label = match name.strip_prefix("cp") {
            Some("866") => "ibm866".to_string(),
            Some(number) => format!("windows-{number}"),
            None => name.to_string(),
        };
        let encoding = encoding_rs::Encoding::for_label(label.as_bytes());
        let encoding = encoding.unwrap_or_else(|| panic!("{label}"));
        let one = [byte];
        let text = encoding.decode_without_bom_handling_and_without_replacement(&one)?;
        Some(text.into_owned())
    };
    let mut apart = Vec::new();
    for (name, characters) in said() {
        // Not one of the standard.
        if name == "cp437" {
            continue;
        }
        let differs = |byte: &u8| match characters[usize::from(*byte)] {
            Some(c) => standard(name, *byte) != Some(c.to_string()),
            None => false,
        };
        let count = (0..=u8::MAX).filter(differs).count();
        if count > 0 {
            apart.push((name, count));
        }
    }
    let expected = [("iso-8859-1", 27), ("iso-8859-9", 25), ("iso-8859-11", 9)];
    assert_eq!(apart, expected);
    assert_eq!(encoding("ISO-8859-1").decode(&[0x80]).unwrap(), "\u{80}");
    assert_eq!(encoding("ISO-8859-9").decode(&[0x80]).unwrap(), "\u{80}");
    assert_eq!(encoding("ISO-8859-11").decode(&[0x80]).unwrap(), "\u{80}");
}
