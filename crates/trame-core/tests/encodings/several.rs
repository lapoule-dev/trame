//! The encodings in which a character is one byte or several: every unit of
//! every one, against what other tools say.
//!
//! The tables are large, so what a tool says is held as a digest: FNV-1a in
//! 64 bits over each unit that is a character, those of one byte first,
//! then those of two, then those of three, each kind in order: its bytes,
//! then the number of its character in four bytes, the high one first.
//! Characters that are left to each user are not taken, and nor is the
//! byte 0x80. Python 3.13 gives them with this, all but one:
//!
//! ```python
//! import sys
//! bytes1 = [bytes([a]) for a in range(256)]
//! bytes2 = [bytes([a, b]) for a in range(256) for b in range(256)]
//! for name in sys.argv[1:]:  # big5 gbk gb2312 euc-jp euc-kr cp932
//!     digest, count = 0xcbf29ce484222325, 0
//!     for unit in bytes1 + bytes2 + [b"\x8f" + two for two in bytes2]:
//!         try:
//!             text = unit.decode(name)
//!         except UnicodeDecodeError:
//!             continue
//!         if len(text) > 1 or text == "\x80" or "\ue000" <= text <= "\uf8ff":
//!             continue
//!         count += 1
//!         for byte in unit + ord(text).to_bytes(4, "big"):
//!             digest = (digest ^ byte) * 0x100000001b3 % 2**64
//!     print(name, count, hex(digest))
//! ```
//!
//! GB 18030 is held in its edition of 2022, which Python does not have:
//! Java 21 gives it (`Charset.forName("gb18030").newDecoder()`), and the C
//! library of GNU (2.39) the same. The digest goes on with the units of
//! four bytes that start with 0x81 to 0x84, and takes every character.

use std::collections::BTreeMap;

use trame_core::encoding::Encoding;

/// A unit that is a character, and the character.
type Unit = (Vec<u8>, char);

/// The encoding of this name.
fn encoding(name: &str) -> Encoding {
    Encoding::named(name).unwrap_or_else(|| panic!("{name} is not known"))
}

/// The one character that a unit is.
fn one(encoding: Encoding, unit: &[u8]) -> Option<char> {
    let text = encoding.decode(unit)?;
    let mut characters = text.chars();
    characters.next().filter(|_| characters.next().is_none())
}

/// Every unit of one byte and of two that is a character, and those of
/// three in EUC-JP, which alone has some.
fn units(encoding: Encoding) -> Vec<Unit> {
    let all = || 0..=u8::MAX;
    let pairs = || all().flat_map(|a| all().map(move |b| [a, b]));
    let ones = all().map(|a| vec![a]);
    let of_three = encoding == Encoding::EucJp;
    let longer = pairs().filter(move |_| of_three);
    let longer = longer.map(|[b, c]| vec![0x8f, b, c]);
    let every = ones.chain(pairs().map(Vec::from)).chain(longer);
    every
        .filter_map(|unit| one(encoding, &unit).map(|c| (unit, c)))
        .collect()
}

/// How many units there are, and their digest.
fn digest(units: &[Unit]) -> (usize, u64) {
    let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
    for (unit, c) in units {
        let number = u32::from(*c).to_be_bytes();
        for byte in unit.iter().chain(&number) {
            digest = (digest ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    (units.len(), digest)
}

/// A character is written when it has one place only: nothing says which of
/// several is meant. Gives how many have several.
fn written_when_at_one_place(name: &str, units: &[Unit]) -> usize {
    let mut places: BTreeMap<char, Vec<&[u8]>> = BTreeMap::new();
    for (unit, c) in units {
        places.entry(*c).or_default().push(unit);
    }
    for (c, places) in &places {
        let expected = match places[..] {
            [only] => Some(only),
            _ => None,
        };
        let found = encoding(name).encode(&c.to_string());
        assert_eq!(found.as_deref(), expected, "{name} {c:?}");
    }
    places.values().filter(|places| places.len() > 1).count()
}

#[test]
fn every_unit_is_the_character_that_another_tool_says() {
    // How many units, their digest, and how many characters stand at two
    // places or more.
    let tables = [
        ("Big5", (13838, 0xb9ec_0943_60e2_efbd), 4),
        ("GBK", (21919, 0xf8ae_4e1f_93fd_3729), 0),
        ("GB2312", (7573, 0xb0c4_99de_4712_c1f2), 0),
        ("EUC-JP", (13137, 0x8a0d_9463_449d_4f9e), 0),
        ("EUC-KR", (8353, 0x84aa_e619_fc2a_c45d), 0),
        ("windows-31j", (7915, 0x4de0_9b70_ee6d_4def), 396),
    ];
    for (name, expected, twice) in tables {
        let mut units = units(encoding(name));
        assert_eq!(written_when_at_one_place(name, &units), twice, "{name}");
        // Python alone reads this one as `~`, which 0x7E is; the filler of
        // Hangul is in the table that Ruby and Perl have.
        if name == "EUC-JP" {
            let tilde = units
                .iter_mut()
                .find(|(unit, _)| *unit == [0x8f, 0xa2, 0xb7]);
            let (_, c) = tilde.unwrap();
            assert_eq!(std::mem::replace(c, '~'), '\u{ff5e}');
        }
        if name == "EUC-KR" {
            let filler = units.iter().position(|(unit, _)| *unit == [0xa4, 0xd4]);
            assert_eq!(units.remove(filler.unwrap()).1, '\u{3164}');
        }
        assert_eq!(digest(&units), expected, "{name}");
    }
}

#[test]
fn every_unit_of_gb_18030_is_the_character_that_another_tool_says() {
    let encoding = encoding("GB18030");
    let mut units = units(encoding);
    assert_eq!(digest(&units), (24068, 0x5dbe_1347_fbf5_28ca));
    let digit = || b'0'..=b'9';
    for (a, b) in (0x81..=0x84).flat_map(|a| digit().map(move |b| (a, b))) {
        for (c, d) in (0x81..=0xfe).flat_map(|c| digit().map(move |d| (c, d))) {
            let unit = vec![a, b, c, d];
            units.extend(one(encoding, &unit).map(|c| (unit, c)));
        }
    }
    assert_eq!(digest(&units), (63488, 0xffcf_138c_0f91_0655));
}

#[test]
fn gb_18030_writes_every_character_in_one_way() {
    let encoding = encoding("GB18030");
    // The characters past U+FFFF follow each other from 0x90308130 on.
    let past = |c: char| {
        let at = u32::from(c).checked_sub(0x10000)?;
        let first = 0x90 + (at / 12600) as u8;
        let second = b'0' + (at / 1260 % 10) as u8;
        let third = 0x81 + (at / 10 % 126) as u8;
        Some(vec![first, second, third, b'0' + (at % 10) as u8])
    };
    // All of the first plane, and one in so many of the others.
    let taken = |c: &char| *c <= '\u{ffff}' || u32::from(*c) % 97 == 0;
    for c in ('\0'..=char::MAX).filter(taken).chain([char::MAX]) {
        let text = c.to_string();
        let written = encoding.encode(&text);
        let written = written.unwrap_or_else(|| panic!("{c:?}"));
        if let Some(expected) = past(c) {
            assert_eq!(written, expected, "{c:?}");
        }
        assert_eq!(encoding.decode(&written), Some(text), "{c:?}");
    }
    let last = [0xe3, 0x32, 0x9a, 0x35];
    assert_eq!(encoding.encode("\u{10ffff}").as_deref(), Some(&last[..]));
    // After the last, after the first plane, and the last that can be.
    for unit in [
        [0xe3, 0x32, 0x9a, 0x36],
        [0x84, 0x31, 0xa5, 0x30],
        [0xfe, 0x39, 0xfe, 0x39],
    ] {
        assert_eq!(encoding.decode(&unit), None, "{unit:02x?}");
    }
}

#[test]
fn many_bytes_are_read_and_written_in_a_time_that_grows_as_they_do() {
    // Many of one character, then one byte that starts another.
    for (name, unit, c) in [
        ("cp1251", &[0xc0][..], 'А'),
        ("SJIS", &[0x82, 0xb1], 'こ'),
        ("EUC-JP", &[0x8f, 0xb0, 0xa1], '丂'),
        ("GB18030", &[0x90, 0x30, 0x81, 0x30], '\u{10000}'),
    ] {
        let many = (1 << 17) / unit.len();
        let mut bytes = unit.repeat(many);
        let text = c.to_string().repeat(many);
        assert_eq!(
            encoding(name).decode(&bytes).as_ref(),
            Some(&text),
            "{name}"
        );
        assert_eq!(
            encoding(name).encode(&text).as_ref(),
            Some(&bytes),
            "{name}"
        );
        bytes.push(if name == "cp1251" { 0x98 } else { unit[0] });
        assert_eq!(encoding(name).decode(&bytes), None, "{name}");
    }
    // Six characters at two places are 64 writings, then one that has one
    // place, many times.
    let many = 10_000;
    let text = "ⅰ".repeat(6) + &"亜".repeat(many);
    let written = encoding("SJIS").writings(&text, 64).unwrap();
    assert_eq!(written.len(), 64);
    for written in written {
        assert_eq!(written.len(), 2 * (6 + many));
        assert!(written.ends_with(&[0x88, 0x9f].repeat(many)));
    }
}
