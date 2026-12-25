//! Texts and their bytes in each encoding, bytes that are no text, and
//! texts that have no bytes: what other tools and the standards say of
//! some. Each table of characters is checked whole beside this.

use trame_core::encoding::Encoding;

use crate::hex;

fn encoding(name: &str) -> Encoding {
    Encoding::named(name).unwrap_or_else(|| panic!("{name} is not known"))
}

#[test]
fn a_text_is_these_bytes_and_no_others() {
    for (name, text, digits) in [
        ("ASCII", "a~\0\u{7f}", "617e007f"),
        ("UTF-8", "aé€😀", "61c3a9e282acf09f9880"),
        ("UTF-8", "\u{10ffff}", "f48fbfbf"),
        // A unit of sixteen bits in the order said, and two for a character
        // above U+FFFF.
        ("UTF-16LE", "a€😀", "6100ac203dd800de"),
        ("UTF-16BE", "a€😀", "006120acd83dde00"),
        // Every byte is a character.
        ("ISO-8859-1", "a\u{80}é\u{ff}", "6180e9ff"),
        ("cp437", "a\u{a0}é░▒▓", "61ff82b0b1b2"),
        ("cp1251", "При№", "cff0e8b9"),
        ("cp1252", "€5“”", "80359394"),
        // Code page 932: the first pair of its table and the last of JIS X
        // 0208, and where that is not the table of JIS.
        ("SJIS", "こんにちは", "82b182f182c982bf82cd"),
        ("SJIS", "ｱa亜\\あ~", "b161889f5c82a07e"),
        ("SJIS", "\u{3000}熙", "8140eaa4"),
        ("SJIS", "＼～∥－", "815f81608161817c"),
        // What Python writes.
        ("Big5", "中文 abc 臺灣ㄅ", "a4a4a4e52061626320bb4fc657a374"),
        (
            "EUC-KR",
            "한국어 abc 漢字",
            "c7d1b1b9beee2061626320f9d3edae",
        ),
        (
            "EUC-JP",
            "日本語 abc ｱｲ 〜−¢",
            "c6fccbdcb8ec20616263208eb18eb220a1c1a1dda1f1",
        ),
        ("GB2312", "中文 abc ・―", "d6d0cec42061626320a1a4a1aa"),
        (
            "GBK",
            "中文 abc 繁體 ·—",
            "d6d0cec42061626320b7b1f37720a1a4a1aa",
        ),
        (
            "GB18030",
            "中文 abc é😀€",
            "d6d0cec42061626320a8a69439fc36a2e3",
        ),
        (
            "windows-31j",
            "日本語 abc ｱｲ ～①",
            "93fa967b8cea2061626320b1b22081608740",
        ),
    ] {
        let bytes = hex(digits);
        assert_eq!(
            encoding(name).decode(&bytes).as_deref(),
            Some(text),
            "{name}"
        );
        assert_eq!(encoding(name).encode(text), Some(bytes), "{name} {text}");
    }
}

#[test]
fn bytes_that_are_not_text_are_none_whatever_is_around_them() {
    for (name, wrong) in [
        ("ASCII", &["80", "ff"][..]),
        // A byte that continues nothing, one that starts nothing; cut short,
        // at the end and before another character.
        ("UTF-8", &["80", "ff", "e381", "e38161"]),
        // Longer than it needs: a slash in two bytes, a zero in two; a
        // surrogate, and above the last character.
        ("UTF-8", &["c0af", "c080", "eda080", "f4908080"]),
        // Half a unit; the first half of a pair before a letter, the second
        // half first, two first halves.
        ("UTF-16LE", &["61", "3dd86100", "00de3dd8", "3dd83dd8"]),
        ("UTF-16BE", &["61", "d83d0061", "de00d83d", "d83dd83d"]),
        ("cp1251", &["98"]),
        ("cp1252", &["81", "8d", "8f", "90", "9d"]),
        // Undefined bytes, two of which the web has.
        ("SJIS", &["80", "a0", "fd", "fe", "ff"]),
        // A second byte that is none: below 0x40, 0x7f, above 0xfc.
        ("SJIS", &["8220", "823f", "827f", "82fd"]),
        // Pairs that the table leaves out, the one past its last, and those
        // of the characters of each user.
        ("SJIS", &["81ad", "829e", "8540", "fc4c", "f040", "f9fc"]),
        // What the web adds: a byte alone, a row before the first, what
        // was added for Hong Kong, the sign of the euro.
        ("Big5", &["80", "ff", "8740", "c87e", "a3e1", "a420"]),
        // What Windows adds: syllables that KS X 1001 does not have.
        ("EUC-KR", &["80", "a0", "ff", "8141", "b061", "c9a1"]),
        // What NEC adds, and three bytes that are none.
        (
            "EUC-JP",
            &["80", "a0", "ff", "ada1", "8ee0", "8fa1a1", "a441"],
        ),
        // Characters of GBK.
        ("GB2312", &["80", "8140", "a2a1", "b040", "f8a1", "a120"]),
        // The sign of the euro, that Windows and the web add; a place of
        // each user; four bytes of GB 18030.
        ("GBK", &["80", "ff", "a2e3", "a140", "81308130"]),
        (
            "GB18030",
            &["80", "ff", "8120", "813081", "81302030", "817f"],
        ),
    ] {
        for digits in wrong {
            let bytes = hex(digits);
            assert_eq!(encoding(name).decode(&bytes), None, "{name} {digits}");
            // A space is the second byte of no pair.
            let space = |before: &str| encoding(name).encode(before).unwrap();
            let around = [space("a"), bytes, space(" ")].concat();
            assert_eq!(encoding(name).decode(&around), None, "{name} {digits}");
        }
    }
}

#[test]
fn a_text_that_has_no_bytes_or_several_is_not_written() {
    for (name, texts) in [
        ("ASCII", &["\u{80}", "aé"][..]),
        ("ISO-8859-1", &["\u{100}", "a€"]),
        // The control character of the number of an undefined byte.
        ("cp1251", &["\u{98}"]),
        ("cp1252", &["\u{81}", "é\u{9d}"]),
        // At three places and at two; what the Encoding Standard adds; the
        // yen, the overline, the wave dash and the minus of JIS; what no
        // table of Japan has.
        ("SJIS", &["￢", "a∵", "ⅰb", "纊"]),
        (
            "SJIS",
            &["\u{80}", "\u{e000}", "¥", "‾", "\u{301c}", "−", "é", "😀"],
        ),
        ("Big5", &["十", "€"]),
    ] {
        for text in texts {
            assert_eq!(encoding(name).encode(text), None, "{name} {text:?}");
        }
    }
}
