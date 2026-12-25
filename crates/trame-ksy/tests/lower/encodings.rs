//! A string in any encoding that is known: compared with a constant, which
//! is written in the encoding of the field, put in order, counted in
//! characters. What cannot be written so is refused by name. The plans are
//! run on bytes by the reference engine.

use trame_core::encoding::Encoding;
use trame_core::lower::MAX_WRITINGS;
use trame_core::plan;
use trame_testing::drawn::drawn;
use trame_testing::lowering::{lowered, reads, refused, same, whether};
use trame_testing::tables::{bytes, table};
use trame_testing::tag;

/// A string that is all the bytes there are, with these keys beside.
const HELD: &str =
    "{meta: {id: t}, seq: [{id: x, type: str, size-eos: true, $}, {id: same, size: 0}]}";

#[test]
fn a_string_in_a_code_page_is_held_to_a_constant_written_in_that_code_page() {
    // The name of the encoding as a description may write it, the constant,
    // and the bytes that are this text there.
    table(
        "
        IBM437 => ░▒▓ => b0b1b2 => true
        cp437 => ░▒▓ => b0b1b2 => true
        Cp437 => ░▒▓ => b0b1b2 => true
        windows-1251 => При№ => cff0e8b9 => true
        CP1251 => При№ => cff0e8b9 => true
        windows-1252 => €5” => 803594 => true
        cp1252 => €5” => 803594 => true
        SJIS => こんにちは => 82b1 82f1 82c9 82bf 82cd => true
        sjis => こんにちは => 82b1 82f1 82c9 82bf 82cd => true
        Shift_JIS => こんにちは => 82b1 82f1 82c9 82bf 82cd => true
        # One byte and two in the same string.
        SJIS => aｱ亜 => 61 b1 889f => true
        # The same character, at the byte of each code page.
        IBM437 => é => 82 => true
        IBM437 => é => e9 => no match
        windows-1252 => é => e9 => true
        windows-1252 => é => 82 => no match
        cp1251 => Ж => c6 => true
        # The bytes of the constant in UTF-8 are not the constant.
        IBM437 => é => 'é' => no match
        SJIS => こ => 'こ' => no match
        # No such character in the code page.
        IBM437 => € => 80 => no match
        windows-1252 => Ж => c6 => no match
        SJIS => é => e9 => no match
        SJIS => € => 80 => no match
        # The yen and the overline, which code page 932 does not have at 5C and
        # 7E, and the wave dash, which it has as another character.
        SJIS => ¥ => 5c => no match
        SJIS => ‾ => 7e => no match
        SJIS => \u{301c} => 8160 => no match
        SJIS => ～ => 8160 => true
        # Nor is it what stands for bytes that are no text: they are no string.
        SJIS => \u{fffd} => 81 => no match
        SJIS => こ\u{fffd} => 82b1 81 => no match
        UTF-8 => \u{fffd} => ff => no match
        ",
        |cells| {
            let constant = cells[1];
            let held =
                |valid: &str| HELD.replace('$', &format!("encoding: {}, valid: {valid}", cells[0]));
            // The same among others, which are found all the same.
            let among = lowered(&held(&format!("{{any-of: ['\"aa\"', '\"{constant}\"']}}")));
            assert_eq!(same(&among, b"aa"), "true", "{constant}");
            let found = same(
                &lowered(&held(&format!("'\"{constant}\"'"))),
                &bytes(cells[2]),
            );
            assert_eq!(same(&among, &bytes(cells[2])), found, "{constant}");
            found
        },
    );
    // Names that are not known.
    for name in ["KOI8-U", "CP950", "IBM4370"] {
        for valid in ["'\"a\"'", "{min: '\"a\"'}"] {
            let found = refused(&HELD.replace('$', &format!("encoding: {name}, valid: {valid}")));
            assert_eq!(found, [format!("t/x: encoding/{name}")]);
        }
    }
}

#[test]
fn a_string_in_a_code_page_chooses_what_is_read_after_it() {
    // A comparison in a condition, and a choice of types on the string.
    // With neither constant there is no flag, and no type for the body.
    let source = "
meta: {id: t}
seq:
  - {id: kind, type: str, size: 2, encoding: SJIS}
  - {id: flag, type: u1, if: kind == \"あ\"}
  - {id: body, type: {switch-on: kind, cases: {'\"あ\"': one, '\"ｱa\"': two}}}
types:
  one: {seq: [{id: byte, type: u1}]}
  two: {seq: [{id: word, type: str, size: 2, encoding: cp1251, valid: '\"да\"'}]}
";
    reads(
        source,
        r#"
        82a0 07 09 => {"kind":"あ","flag":7,"body":{"byte":9}}
        b161 e4e0 => {"kind":"ｱa","body":{"word":"да"}}
        b161 e4e1 => no match
        82a1 07 09 => {"kind":"ぃ"}
        "#,
    );
}

#[test]
fn the_value_compared_is_the_one_without_its_terminator_and_its_padding() {
    reads(
        "{meta: {id: t}, seq: [{id: x, $}, {id: after, type: u1}]}",
        r#"
        type: strz, encoding: SJIS, valid: '"こ"' => 82b1 00 05 => {"x":"こ","after":5}
        => 82b2 00 05 => no match
        => 82b1 61 00 05 => no match
        type: str, size: 5, pad-right: 0x20, encoding: cp437, valid: '"░▒▓"' => b0b1b2 2020 05 => {"x":"░▒▓","after":5}
        => b0b1b2 2021 05 => no match
        # A terminator that is the second byte of a pair ends the string there,
        # as it ends any bytes: the string is never the character, and no input
        # is valid. Without the constant, it is cut there and is not text.
        type: str, size: 2, terminator: 0x41, encoding: SJIS, valid: '"ア"' => 8341 05 => no match
        => 8342 05 => no match
        type: str, size: 2, terminator: 0x41, encoding: SJIS => 8341 05 => {"x":{"encoding":"SJIS","bytes":"83"},"after":5}
        => 8342 05 => {"x":"ィ","after":5}
        "#,
    );
    // The second byte of one of the places of a character ends the string,
    // that of the others does not; and the last byte of one is the padding.
    let source = "{meta: {id: t}, seq: [{id: x, type: str, size: 4, encoding: SJIS, valid: '\"￢\"', $}, {id: same, size: 0}]}";
    whether(
        source,
        "81ca 5461 | eef9 5454 | fa54 5454",
        "terminator: 0x54 => true true -",
    );
    whether(
        source,
        "81ca f9f9 | eef9 f9f9 | fa54 f9f9 | fa54 f9f8",
        "pad-right: 0xf9 => true - true -",
    );
}

/// Encodings with the bytes of some characters of each, and what is no
/// text. Three characters stand at several places in code page 932.
const LETTERS: &str = "
    IBM437 => 41 7a 82 e1 9b b0
    windows-1251 => 41 7a c6 cf 98
    windows-1252 => 41 7a e9 80 81
    SJIS => 41 7a 8160 b1 82a0 81ca eef9 fa54 81e6 879a fa5b eeef fa40 81
    EUC-JP => 41 7a b0a1 8eb1 8fb0a1 a1
    EUC-KR => 41 7a b0a1 a1a1 fe
    Big5 => 41 7a a440 a441 81
    GB2312 => 41 7a b0a1 a1a1 fe
    GBK => 41 7a 8140 b0a1 fe
    GB18030 => 41 7a 8140 81308130 90308130 b0a1 fe 8130
    UTF-8 => 41 7a c3a9 e282ac f09f9880 a9 e282
    UTF-16LE => 4100 7a00 e900 acff 3dd800de 00dc 41
    UTF-16BE => 0041 007a 00e9 ffac d83dde00 dc00 41
    UTF-16 => 0041 007a fffe feff 4100 ffac d83dde00 dc00 41
    UTF-32LE => 41000000 7a000000 00f60100 41
    UTF-32BE => 00000041 0000007a 0001f600 41
    UTF-32 => 00000041 0000007a 0000feff fffe0000 41000000 0001f600 41
";

#[tag(drawn)]
#[test]
fn a_string_is_compared_and_counted_as_its_characters_are() {
    let encodings = LETTERS.trim().lines().map(|line| {
        let (name, letters) = line.trim().split_once(" => ").unwrap();
        let letters: Vec<Vec<u8>> = letters.split(' ').map(bytes).collect();
        (name, Encoding::named(name).unwrap(), letters)
    });
    let encodings: Vec<_> = encodings.collect();
    drawn(1500, 24, |c| {
        let at = c.below(encodings.len());
        let (name, encoding, letters) = &encodings[at];
        let mut drawn = || {
            let mut word = Vec::new();
            while word.len() < 12 && c.one_in(2) || word.is_empty() {
                word.extend(&letters[c.below(letters.len())]);
            }
            word
        };
        let (word, constant) = (drawn(), drawn());
        let Some(constant) = encoding
            .decode(&constant)
            .filter(|text| !text.contains('\0'))
        else {
            return;
        };
        let source = format!(
            "
meta: {{id: t, encoding: {name}}}
seq:
  - {{id: x, type: str, size: {}}}
  - {{id: is, size: 0, if: 'x == \"{constant}\"'}}
  - {{id: less, size: 0, if: 'x < \"{constant}\"'}}
  - {{id: starts, size: 0, if: 'x.length != 0 and x.substring(0, 1) == \"A\"'}}
  - {{id: count, size: x.length}}
",
            word.len()
        );
        let plan = lowered(&source).plan;
        let found = plan::run(&plan, &[&word[..], &[7; 16]].concat()).unwrap();
        let text = encoding.decode(&word);
        // What is no text may have no first character.
        let Some(found) = found else {
            assert!(text.is_none(), "{name} {word:02x?} {constant:?}");
            return;
        };
        let of = |field: &str| {
            found
                .spans
                .iter()
                .find(|span| plan.fields[span.field as usize] == format!("t/{field}"))
        };
        let count = of("count").map_or(0, |span| span.end - span.start) as usize;
        let said = [of("is"), of("less"), of("starts")].map(|span| span.is_some());
        let Some(text) = text else {
            // It is no constant, and whatever is counted, there is an end to
            // it.
            assert!(
                !said[0] && count <= word.len(),
                "{name} {word:02x?} {constant:?}"
            );
            return;
        };
        let expected = [text == constant, text < constant, text.starts_with('A')];
        assert_eq!(
            (said, count),
            (expected, text.chars().count()),
            "{name} {word:02x?} {text:?} {constant:?}"
        );
    });
}

#[test]
fn a_constant_written_in_too_many_ways_is_refused() {
    // Each of these characters stands at two places: 2 to the 6 ways, and 2
    // to the 7. As many as there can be do not take longer to refuse.
    let ways = |count: usize| {
        HELD.replace(
            '$',
            &format!("encoding: SJIS, valid: '\"{}\"'", "ⅰ".repeat(count)),
        )
    };
    assert_eq!(
        same(&lowered(&ways(6)), &bytes("eeef fa40").repeat(3)),
        "true"
    );
    let past = "t/x: encoding/a constant written in more than 64 ways";
    assert_eq!(
        (MAX_WRITINGS, refused(&ways(7)), refused(&ways(10_000))),
        (64, vec![past.into()], vec![past.into()])
    );
}

#[test]
fn two_strings_are_written_again_only_where_their_bytes_do_not_say() {
    // How many of the two are, to be found the same and put in order.
    table(
        "
        # The same text in either order; one character at two places.
        UTF-16 => 2 2
        utf32 => 2 2
        SJIS => 2 2
        windows-31j => 2 2
        Big5 => 2 2
        # Where the low byte comes first, bytes are not in the order of
        # characters; nor are they in UTF-16, past U+FFFF.
        UTF-16LE => 0 2
        UTF-16BE => 0 2
        UTF-32LE => 0 2
        GB2312 => 0 2
        GB18030 => 0 2
        EUC-JP => 0 2
        UTF-32BE => 0 0
        UTF-8 => 0 0
        windows-1252 => 0 0
        ",
        |cells| {
            let again = |op: &str| {
                let source = format!(
                    "{{meta: {{id: t, encoding: {}}}, seq: [{{id: a, type: str, size: 4}}, {{id: b, type: str, size: 4}}, {{id: same, size: 0, if: 'a {op} b'}}]}}",
                    cells[0]
                );
                format!("{:?}", lowered(&source).plan)
                    .matches("make: Make")
                    .count()
            };
            assert_eq!((again("=="), again("<")), (again("!="), again(">=")));
            format!("{} {}", again("=="), again("<"))
        },
    );
}

#[test]
fn a_long_string_is_measured_within_what_a_run_may_take() {
    let len = 300_000;
    for (name, unit) in [
        ("SJIS", &[0x88, 0x9f][..]),
        ("EUC-JP", &[0x8f, 0xb0, 0xa1]),
        ("GB18030", &[0x90, 0x30, 0x81, 0x30]),
        ("GB18030", b"a"),
        ("UTF-16", &[0xd8, 0x3d, 0xde, 0x00]),
        ("UTF-32", &[0, 0, 0, 0x61]),
    ] {
        // The last character, and past the end, where there is no part.
        let count = len / unit.len();
        for (part, there) in [
            (format!("{}, {count}", count - 1), true),
            ("4294967295, 4294967295".into(), false),
        ] {
            let source = format!(
                "{{meta: {{id: t, encoding: {name}}}, seq: [{{id: x, type: str, size: {len}}}, \
                 {{id: same, size: 0, if: 'x.length == {count} and x.substring({part}) != \"b\"'}}]}}"
            );
            let found = plan::run(&lowered(&source).plan, &unit.repeat(count)).unwrap();
            assert_eq!(
                found.map(|found| found.spans.len()),
                there.then_some(2),
                "{name}"
            );
        }
    }
}
