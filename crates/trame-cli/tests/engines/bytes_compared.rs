//! Bytes and strings compared with each other or put in order, read by
//! every engine: the compiled engine gives the data the reference engine
//! gives, on the same bytes, and that data is what the bytes hold.

use std::cmp::Ordering;

use trame_core::plan::most_steps;
use trame_testing::agreement::{json as agreed, of_corpus};
use trame_testing::engines::{self, parsers};
use trame_testing::inputs::words;
use trame_testing::lowering::described_in;
use trame_testing::tag;

/// The fields of no byte that the data has, of those that say how two
/// values stand: `lt`, `le`, `eq`, `ne`, `ge`, `gt`.
fn relations(data: &str) -> Vec<&'static str> {
    let names = ["lt", "le", "eq", "ne", "ge", "gt"];
    let found = |name: &&str| data.contains(&format!("\"{name}\":"));
    names.into_iter().filter(found).collect()
}

/// The same of an order.
fn expected(order: Ordering) -> Vec<&'static str> {
    match order {
        Ordering::Less => vec!["lt", "le", "ne"],
        Ordering::Equal => vec!["le", "eq", "ge"],
        Ordering::Greater => vec!["ne", "ge", "gt"],
    }
}

/// A field of no byte for each way two values may stand.
const RELATIONS: &str = "
  - id: lt
    size: 0
    if: a < b
  - id: le
    size: 0
    if: a <= b
  - id: eq
    size: 0
    if: a == b
  - id: ne
    size: 0
    if: a != b
  - id: ge
    size: 0
    if: a >= b
  - id: gt
    size: 0
    if: a > b
";

#[test]
fn the_engines_put_bytes_in_the_same_order() {
    // Two values, each up to a zero: every pair of words of two bytes at
    // most, over four bytes that are far apart.
    let source = described_in(
        "ASCII",
        &format!("seq:\n  - id: a\n    terminator: 0\n  - id: b\n    terminator: 0{RELATIONS}"),
    );
    let parsers = parsers(&source);
    let words = words(&[0x01, 0x7f, 0x80, 0xff], 2);
    for a in &words {
        for b in &words {
            let input = [&a[..], &[0], &b[..], &[0]].concat();
            let data = agreed(&parsers, &input).expect("two values");
            assert_eq!(relations(&data), expected(a.cmp(b)), "{a:?} {b:?}");
        }
    }
}

#[test]
fn the_engines_put_bytes_and_strings_in_order_with_a_constant() {
    // On either side of it, and as a bound of what is valid, for every
    // word of three letters at most: what a constant is compared with is
    // looked at byte by byte.
    let words = words(b"abc", 3);
    for constant in ["", "b", "bb", "bab"] {
        let bytes = format!("{:?}.as<bytes>", constant.as_bytes());
        let text = format!("\"{constant}\"");
        for (keys, written) in [("type: str", text), ("doc: bytes", bytes)] {
            let asked = |a: &str, b: &str| {
                let lines = RELATIONS.replace("if: a", &format!("if: '{a}"));
                let lines = lines.replace(" b\n", &format!(" {b}'\n"));
                let field = format!("seq:\n  - {{id: a, terminator: 0, {keys}}}");
                parsers(&described_in("ASCII", &format!("{field}{lines}")))
            };
            let (after, before) = (asked("a", &written), asked(&written, "a"));
            let bounded = ["min", "max"].map(|bound| {
                let valid = format!("valid: {{{bound}: '{written}'}}");
                let field = format!("seq:\n  - {{id: a, terminator: 0, {keys}, {valid}}}\n");
                parsers(&described_in("ASCII", &field))
            });
            for word in &words {
                let input = [&word[..], &[0]].concat();
                let order = word[..].cmp(constant.as_bytes());
                for (parsers, order) in [(&after, order), (&before, order.reverse())] {
                    let data = agreed(parsers, &input).expect("a word");
                    let found = relations(&data);
                    assert_eq!(found, expected(order), "{word:?}, {written} {keys}");
                }
                let held = bounded.each_ref().map(|one| agreed(one, &input).is_some());
                let expected = [order.is_ge(), order.is_le()];
                assert_eq!(held, expected, "{word:?}, {written} {keys}");
            }
        }
    }
}

#[test]
fn the_engines_compare_what_was_not_read_the_same() {
    // A value that was not read is like no other: only `!=` holds.
    let source = described_in(
        "ASCII",
        &format!(
            "seq:\n  - id: n\n    type: u1\n  - id: a\n    size: 1\n    if: n & 1 != 0\n  - id: b\n    size: 1\n    if: n & 2 != 0{RELATIONS}"
        ),
    );
    let parsers = parsers(&source);
    for n in 0..3_u8 {
        let input = [n, b'x', b'x'];
        let data = agreed(&parsers, &input).expect("a count");
        assert_eq!(relations(&data), ["ne"], "{n}");
    }
    let data = agreed(&parsers, b"\x03xy").expect("two values");
    assert_eq!(relations(&data), expected(Ordering::Less));
}

#[test]
fn the_engines_compare_values_of_other_structures_the_same() {
    // Records of a name and bytes, up to one whose bytes are those of the
    // first; each says how its name stands to the name above.
    let source = described_in(
        "UTF-8",
        "
seq:
  - id: key
    type: strz
  - id: first
    type: record
  - id: records
    type: record
    repeat: until
    repeat-until: _.raw == first.raw
types:
  record:
    seq:
      - id: name
        type: strz
      - id: len
        type: u1
      - id: raw
        size: len
      - id: before
        size: 0
        if: name < _root.key
      - id: same
        size: 0
        if: name == _parent.key
      - id: after
        size: 0
        if: name > _root.key
",
    );
    let parsers = parsers(&source);
    let input = b"key\0a\0\x02xy\
        kex\0\x02xz\
        key\0\x03xy!\
        kez\0\x01x\
        \xc3\xa9\0\x02xy\
        left";
    let data = agreed(&parsers, input).expect("records");
    assert_eq!(
        data,
        concat!(
            r#"{"key":"key","first":{"name":"a","len":2,"raw":"7879","before":""},"#,
            r#""records":[{"name":"kex","len":2,"raw":"787a","before":""},"#,
            r#"{"name":"key","len":3,"raw":"787921","same":""},"#,
            r#"{"name":"kez","len":1,"raw":"78","after":""},"#,
            r#"{"name":"é","len":2,"raw":"7879","after":""}]}"#
        )
    );
    // Records that never have the bytes of the first are no match.
    assert_eq!(agreed(&parsers, b"key\0a\0\x02xy\0\x02xz"), None);
}

#[test]
fn the_engines_write_a_number_as_text_the_same() {
    // A signed byte, and a field of no byte for each text that it is
    // when it is written: every byte, against what Rust writes.
    let texts = ["0", "5", "-5", "127", "-128", "05", "+5", "-0", "12", ""];
    let fields: String = (texts.iter().zip(0..))
        .map(|(text, at)| format!("  - id: t{at}\n    size: 0\n    if: x.to_s == \"{text}\"\n"))
        .collect();
    let source = described_in("ASCII", &format!("seq:\n  - id: x\n    type: s1\n{fields}"));
    let parsers = parsers(&source);
    for byte in 0..=255_u8 {
        let written = (byte as i8).to_string();
        let data = agreed(&parsers, &[byte]).expect("a byte");
        for (text, at) in texts.iter().zip(0..) {
            let found = data.contains(&format!("\"t{at}\":"));
            assert_eq!(found, written == *text, "{byte} {text:?}: {data}");
        }
    }
}

#[test]
fn the_engines_look_at_a_byte_where_a_number_says() {
    // The byte at the place of each round ends a repetition, and a place
    // that the structure above says is looked at in bytes of a size.
    let rest = "seq:\n  - id: raw\n    size: 4\n  - id: items\n    type: u1\n    repeat: until\n    repeat-until: raw[_index] == 0x2e\n";
    let parsers = parsers(&described_in("ASCII", rest));
    let data = agreed(&parsers, b"ab.d1234");
    assert_eq!(
        data.as_deref(),
        Some(r#"{"raw":"61622e64","items":[49,50,51]}"#)
    );
    assert_eq!(agreed(&parsers, b"abcd1234"), None);
    let rest = "seq:\n  - id: n\n    type: u1\n  - id: box\n    type: box\n    size: 4\ntypes:\n  box:\n    seq:\n      - id: raw\n        size: 3\n      - id: found\n        size: raw[_parent.n] - 0x62\n";
    let parsers = self::parsers(&described_in("ASCII", rest));
    let data = agreed(&parsers, b"\x02abcd");
    assert_eq!(
        data.as_deref(),
        Some(r#"{"n":2,"box":{"raw":"616263","found":"64"}}"#)
    );
    assert_eq!(agreed(&parsers, b"\x03abcd"), None);
}

#[tag(slow)]
#[test]
fn the_engines_read_elements_of_no_byte_the_same() {
    // Words up to a `.` that is not taken, until one has as many letters
    // as a byte read first says: every engine has the word of no letter
    // that ends them, where there is one.
    let source = described_in(
        "ASCII",
        "seq:\n  - id: n\n    type: u1\n  - id: words\n    terminator: 0x2e\n    consume: false\n    repeat: until\n    repeat-until: _.length == n\n  - id: rest\n    size-eos: true\n",
    );
    let parsers = parsers(&source);
    let endless = |len| format!("more than {} steps", most_steps(len));
    for word in words(b"a.", 4) {
        for n in 0..3_u8 {
            let input = [&[n][..], &word[..]].concat();
            // The first word, and the empty one that every other is.
            let first = word.split(|byte| *byte == b'.').next().unwrap_or_default();
            let hex: String = first.iter().map(|byte| format!("{byte:02x}")).collect();
            let rest: String = (word[first.len()..].iter())
                .map(|byte| format!("{byte:02x}"))
                .collect();
            // A word is read up to its `.`: there is none without one.
            let ended = first.len() < word.len();
            let expected = match (ended, first.len() == usize::from(n), n) {
                (false, ..) => None,
                (true, true, _) => {
                    Some(format!(r#"{{"n":{n},"words":["{hex}"],"rest":"{rest}"}}"#))
                }
                (true, false, 0) => Some(format!(
                    r#"{{"n":{n},"words":["{hex}",""],"rest":"{rest}"}}"#
                )),
                // Every other word is empty, and so none is of `n` letters.
                (true, false, _) => Some(endless(input.len())),
            };
            assert_eq!(engines::agreed(&parsers, &input), expected, "{input:?}");
        }
    }
}

#[test]
fn the_engines_find_which_constant_a_made_string_is() {
    // Two strings and a byte, and a field of no byte for each thing that
    // is said of what is made of them.
    type Said = (&'static str, fn(&str, &str, u8) -> bool);
    let said: [Said; 12] = [
        (r#"a + b == "ab""#, |a, b, _| format!("{a}{b}") == "ab"),
        (r#"a + b != "ba""#, |a, b, _| format!("{a}{b}") != "ba"),
        (r#"(a + b).reverse == "abb""#, |a, b, _| {
            format!("{a}{b}") == "bba"
        }),
        (r#""a" + b == "ab""#, |_, b, _| b == "b"),
        (r#""b" + b == "ab""#, |_, _, _| false),
        (r#"b + "a" == "ba""#, |_, b, _| b == "b"),
        (r#"b + "b" == "ba""#, |_, _, _| false),
        (r#"a + b + a == "aba""#, |a, b, _| {
            format!("{a}{b}{a}") == "aba"
        }),
        (r#"f"{a}{b}" == "ba""#, |a, b, _| format!("{a}{b}") == "ba"),
        (r#"f"{a}-{n}" == "a-7""#, |a, _, n| {
            format!("{a}-{n}") == "a-7"
        }),
        (r#"n.to_s + b == "12b""#, |_, b, n| {
            format!("{n}{b}") == "12b"
        }),
        (r#"n.to_s + n.to_s == "11""#, |_, _, n| {
            format!("{n}{n}") == "11"
        }),
    ];
    let fields: String = (said.iter().zip(0..))
        .map(|((cond, _), at)| format!("  - id: s{at}\n    size: 0\n    if: '{cond}'\n"))
        .collect();
    let source = described_in(
        "ASCII",
        &format!(
            "seq:\n  - id: a\n    type: strz\n  - id: b\n    type: strz\n  - id: n\n    type: u1\n{fields}"
        ),
    );
    let parsers = parsers(&source);
    let words = words(b"ab", 2);
    for (a, b) in words.iter().flat_map(|a| words.iter().map(move |b| (a, b))) {
        for n in [1, 7, 12] {
            let data =
                agreed(&parsers, &[&a[..], &[0], &b[..], &[0, n]].concat()).expect("two strings");
            let (a, b) = (str::from_utf8(a).unwrap(), str::from_utf8(b).unwrap());
            for ((cond, holds), at) in said.iter().zip(0..) {
                let found = data.contains(&format!("\"s{at}\":"));
                assert_eq!(found, holds(a, b, n), "{cond} of {a:?}, {b:?}, {n}: {data}");
            }
        }
    }
}

/// The names of the entries of an archive, as the data writes them: in
/// hexadecimal.
fn names(data: &str) -> Vec<&str> {
    let key = "\"name_key\":{\"len_body\":4,\"body\":\"name\",\"padding\":\"00000000\"},\"name\":{\"len_body\":";
    let name = |(at, _): (usize, &str)| {
        let rest = &data[at + key.len()..];
        let from = rest.find("\"body\":\"").unwrap() + 8;
        &rest[from..from + rest[from..].find('"').unwrap()]
    };
    data.match_indices(key).map(name).collect()
}

/// A copy of a file where the first of these bytes is another.
fn with(file: &[u8], found: &[u8], first: u8) -> Vec<u8> {
    let at = file.windows(found.len()).position(|bytes| bytes == found);
    let mut other = file.to_vec();
    other[at.expect("the bytes of a name")] = first;
    other
}

#[test]
fn the_engines_read_the_archives_of_the_corpus_the_same() {
    // The entries of a directory of a Nix archive are in the order of
    // their names, each after the one before it: three files of the
    // corpus, read with the description of the gallery.
    let one =
        "archive/nix_nar.ksy/295f319f8fa8dd1dc505f42bf9ffc852f5f6c095ee3c57530326d81d4504f246";
    let Some((parsers, file)) = of_corpus("archive/nix_nar.ksy", one) else {
        return;
    };
    let data = agreed(&parsers, &file).expect("an archive of one file");
    assert!(names(&data).is_empty(), "{data}");
    assert!(
        data.contains(r#""file_data":{"len_contents":1,"contents":"78","#),
        "{data}"
    );

    // A directory of four entries.
    let simple =
        "archive/nix_nar.ksy/5541059d587830b4ad3369e703f2a6639d148cd116637d61ad6f2df047e93353";
    let (_, file) = of_corpus("archive/nix_nar.ksy", simple).unwrap();
    let data = agreed(&parsers, &file).expect("an archive of a directory");
    let hex = |name: &str| -> String { name.bytes().map(|byte| format!("{byte:02x}")).collect() };
    let expected = ["empty-subdir", "emptyfile", "hello", "link"].map(hex);
    assert_eq!(names(&data), expected);
    // A name that still comes after the one before it, and before the
    // next: the archive is read.
    let data = agreed(&parsers, &with(&file, b"hello\0\0\0", b'i'));
    let expected = ["empty-subdir", "emptyfile", "iello", "link"].map(hex);
    assert_eq!(names(&data.expect("names in order")), expected);
    // A name that comes before the one before it, or after the next: no
    // archive.
    assert_eq!(agreed(&parsers, &with(&file, b"hello\0\0\0", b'a')), None);
    assert_eq!(agreed(&parsers, &with(&file, b"hello\0\0\0", b'm')), None);
    assert_eq!(agreed(&parsers, &with(&file, b"link\0\0\0\0", b'a')), None);
    // Nor a name that is the one before it: `emptyfile` twice, the first
    // in the place of `empty-subdir`, of the same padded size.
    let mut twice = file.clone();
    let first = twice.windows(12).position(|name| name == b"empty-subdir");
    let first = first.expect("the first name");
    twice[first - 8] = 9;
    twice[first..first + 12].copy_from_slice(b"emptyfile\0\0\0");
    assert_eq!(agreed(&parsers, &twice), None);
    twice[first + 8] = b'd';
    let data = agreed(&parsers, &twice).expect("names in order");
    assert_eq!(names(&data)[..2], ["emptyfild", "emptyfile"].map(hex));

    // Directories inside one another, each with its own names in order.
    let case =
        "archive/nix_nar.ksy/0fd02d2a3755ef185d46e12b4bf018162133210d2ee347f0262d59717f97f4d0";
    let (_, file) = of_corpus("archive/nix_nar.ksy", case).unwrap();
    let data = agreed(&parsers, &file).expect("an archive of directories");
    let expected = [
        "x",
        "FOO",
        "Foo",
        "foo",
        "A",
        "foo",
        "a",
        "foo",
        "foo-1",
        "foo0",
        "xt_CONNMARK.h",
        "xt_CONNmark.h",
        "xt_connmark.h",
    ];
    assert_eq!(names(&data), expected.map(hex));
    // The last name of the last directory, before the one before it.
    let other = with(&file, b"xt_connmark.h", b'a');
    assert_eq!(agreed(&parsers, &other), None);
    // An order of bytes, not of letters: `Foo` after `FOO`, and `FOo`
    // too; `EOO` is not.
    let other = with(&file, b"oo\0\0\0\0\0\x04\0\0\0\0\0\0\0node", b'O');
    assert!(agreed(&parsers, &other).is_some());
    let other = with(&file, b"Foo\0\0\0\0\0", b'E');
    assert_eq!(agreed(&parsers, &other), None);
}
