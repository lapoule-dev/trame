//! Bytes and strings compared with each other or put in order, read by
//! every engine: the compiled engine gives the data the reference engine
//! gives, on the same bytes, and that data is what the bytes hold.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// The data of these bytes, which every engine gives: nothing when they do
/// not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// A description whose first type is `t`, little-endian, with strings in
/// an encoding.
fn described_in(encoding: &str, rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: {encoding}\n{rest}")
}

/// Every word over these letters, up to a length, the short ones first.
fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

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
    // Two values, each up to a zero: every pair of words of three bytes
    // at most, over four bytes that are far apart.
    let source = described_in(
        "ASCII",
        &format!("seq:\n  - id: a\n    terminator: 0\n  - id: b\n    terminator: 0{RELATIONS}"),
    );
    let parsers = parsers(&source);
    let words = words(&[0x01, 0x7f, 0x80, 0xff], 3);
    for a in &words {
        for b in &words {
            let input = [&a[..], &[0], &b[..], &[0]].concat();
            let data = agreed(&parsers, &input).expect("two values");
            assert_eq!(relations(&data), expected(a.cmp(b)), "{a:?} {b:?}");
        }
    }
}

#[test]
fn the_engines_put_strings_in_the_same_order() {
    // The same of strings in three encodings where the bytes say the
    // order, the second value being joined from two that are read.
    let fields =
        "seq:\n  - id: a\n    type: strz\n  - id: b1\n    type: strz\n  - id: b2\n    type: strz\n";
    let joined = RELATIONS.replace(" b\n", " b1 + b2\n");
    for encoding in ["ASCII", "UTF-8", "ISO-8859-1"] {
        let parsers = parsers(&described_in(encoding, &format!("{fields}{joined}")));
        let words = words(b"ab\xc3", 2);
        for a in &words {
            for b1 in &words {
                for b2 in &words[..4] {
                    let input = [&a[..], &[0], &b1[..], &[0], &b2[..], &[0]].concat();
                    let data = agreed(&parsers, &input).expect("three strings");
                    let b = [&b1[..], &b2[..]].concat();
                    assert_eq!(relations(&data), expected(a.cmp(&b)), "{a:?} {b1:?} {b2:?}");
                }
            }
        }
    }
}

#[test]
fn the_engines_order_the_characters_of_a_code_page_the_same() {
    // One character each, in code page 437: every pair of bytes, in the
    // order of the characters that the bytes are.
    let source = described_in(
        "IBM437",
        &format!(
            "seq:\n  - id: a\n    type: str\n    size: 1\n  - id: b\n    type: str\n    size: 1{RELATIONS}"
        ),
    );
    let parsers = parsers(&source);
    let character = |byte: u8| {
        let text = trame_core::encoding::Encoding::Ibm437.decode(&[byte]);
        text.unwrap().chars().next().unwrap()
    };
    for a in 0..=255_u8 {
        for b in (0..=255_u8).step_by(7).chain([a]) {
            let data = agreed(&parsers, &[a, b]).expect("two characters");
            let order = character(a).cmp(&character(b));
            assert_eq!(relations(&data), expected(order), "{a:#x} {b:#x}");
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
    // A place, four bytes, then as many bytes as the one at that place
    // says: every place, against what Rust finds there.
    let rest = "seq:\n  - id: n\n    type: u1\n  - id: raw\n    size: 4\n  - id: found\n    size: raw[n]\n  - id: rest\n    size-eos: true\n";
    let parsers = parsers(&described_in("ASCII", rest));
    let after = b"wxyz";
    for raw in [[0, 1, 2, 3], [3, 0, 4, 1], [5, 2, 255, 0]] {
        for n in 0..=255_u8 {
            let input = [&[n][..], &raw, after].concat();
            let count = raw.get(usize::from(n)).map(|count| usize::from(*count));
            let expected = count.filter(|count| *count <= after.len()).map(|count| {
                let found: String = after[..count].iter().map(|b| format!("{b:02x}")).collect();
                format!("\"found\":\"{found}\",")
            });
            let data = agreed(&parsers, &input);
            match (&data, &expected) {
                (Some(data), Some(expected)) => assert!(data.contains(expected), "{n}: {data}"),
                (None, None) => {}
                _ => panic!("{raw:?} {n}: {data:?}, not {expected:?}"),
            }
        }
    }
    // The byte at the place of each round ends a repetition, and a place
    // that the structure above says is looked at in bytes of a size.
    let rest = "seq:\n  - id: raw\n    size: 4\n  - id: items\n    type: u1\n    repeat: until\n    repeat-until: raw[_index] == 0x2e\n";
    let parsers = self::parsers(&described_in("ASCII", rest));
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

#[test]
fn the_engines_ask_a_method_of_another_structure_the_same() {
    // A string of two characters, and a structure below with a field of
    // no byte for each thing that it asks of the string: of the structure
    // above, of the first one, and of one that it is handed.
    let asked = [
        ("above", r#"_parent.rec.name.substring(0, 1) == "a""#),
        ("first", r#"_root.rec.name.substring(1, 2) == "b""#),
        ("number", "_parent.rec.name.to_i(16) == 0xab"),
        ("handed", r#"p.name.substring(1, 2) + "!" == "b!""#),
        ("radix", "p.name.to_i(36) == 371"),
    ];
    let fields: String = asked
        .iter()
        .map(|(id, cond)| format!("      - id: {id}\n        size: 0\n        if: '{cond}'\n"))
        .collect();
    let rest = format!(
        "seq:\n  - id: rec\n    type: rec\n  - id: box\n    type: box(rec)\ntypes:\n  rec:\n    seq:\n      - id: name\n        type: str\n        size: 2\n  box:\n    params:\n      - id: p\n        type: rec\n    seq:\n{fields}"
    );
    let parsers = parsers(&described_in("ASCII", &rest));
    for (name, expected) in [
        ("ab", &["above", "first", "number", "handed", "radix"][..]),
        ("aa", &["above"]),
        ("bb", &["first", "handed"]),
        ("cc", &[]),
    ] {
        let data = agreed(&parsers, name.as_bytes()).expect(name);
        for (id, _) in asked {
            let found = data.contains(&format!("\"{id}\":"));
            assert_eq!(found, expected.contains(&id), "{name} {id}: {data}");
        }
    }
    // A string that writes no number in the radix asked is no match.
    assert_eq!(agreed(&parsers, b"zz"), None);
}

#[test]
fn the_engines_read_a_last_element_of_no_byte_the_same() {
    // Words up to a `.` that is not taken, until one has as many letters
    // as a byte read first says: every engine has the word of no letter
    // that ends them, where there is one.
    let source = described_in(
        "ASCII",
        "seq:\n  - id: n\n    type: u1\n  - id: words\n    terminator: 0x2e\n    consume: false\n    repeat: until\n    repeat-until: _.length == n\n  - id: rest\n    size-eos: true\n",
    );
    let parsers = parsers(&source);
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
            let expected = match (ended, first.len() == n.into(), n) {
                (false, ..) => None,
                (true, true, _) => {
                    Some(format!(r#"{{"n":{n},"words":["{hex}"],"rest":"{rest}"}}"#))
                }
                (true, false, 0) => Some(format!(
                    r#"{{"n":{n},"words":["{hex}",""],"rest":"{rest}"}}"#
                )),
                (true, false, _) => None,
            };
            assert_eq!(agreed(&parsers, &input), expected, "{input:?}");
        }
    }
}

#[test]
fn the_engines_find_which_constant_a_made_string_is() {
    // Two strings and a byte, and a field of no byte for each thing that
    // is said of what is made of them.
    type Said = (&'static str, fn(&str, &str, u8) -> bool);
    let said: [Said; 8] = [
        (r#"a + b == "ab""#, |a, b, _| format!("{a}{b}") == "ab"),
        (r#"a + b != "ba""#, |a, b, _| format!("{a}{b}") != "ba"),
        (r#"(a + b).reverse == "abb""#, |a, b, _| {
            format!("{a}{b}") == "bba"
        }),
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

/// The directory of the submodules of Kaitai Struct, when both are there.
fn kaitai() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    if !root.join("tests/formats").is_dir() || !root.join("formats/image").is_dir() {
        eprintln!("skipped: no suite and gallery of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(root)
}

/// The data that every engine gives of a file of the suite, read with a
/// description of the suite.
fn of_suite(kaitai: &Path, name: &str, file: &str) -> Option<String> {
    let formats = kaitai.join("tests/formats");
    let description = formats.join(format!("{name}.ksy"));
    let parsers = Engine::ALL.map(|engine| {
        Parser::load(&description, &formats, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    let input = std::fs::read(kaitai.join("tests/src").join(file)).unwrap();
    agreed(&parsers, &input)
}

#[test]
fn the_engines_read_the_files_of_the_suite_the_same() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    let read = |name: &str, file: &str| of_suite(&kaitai, name, file);
    assert_eq!(
        read("expr_bytes_cmp", "fixed_struct.bin").as_deref(),
        Some(concat!(
            r#"{"one":"50","two":"41434b","ack":"41434b","ack2":"41434b32","hi_val":"9043","#,
            r#""is_eq":true,"is_ne":false,"is_lt":true,"is_gt":false,"is_le":true,"#,
            r#""is_ge":false,"is_lt2":false,"is_gt2":true}"#
        ))
    );
    assert_eq!(
        read("expr_3", "fixed_struct.bin").as_deref(),
        Some(concat!(
            r#"{"one":80,"two":"ACK","three":"@ACK","four":"_ACK_","is_str_eq":true,"#,
            r#""is_str_ne":false,"is_str_lt":true,"is_str_gt":false,"is_str_le":true,"#,
            r#""is_str_ge":false,"is_str_lt2":true,"test_not":true}"#
        ))
    );
    // A choice on bytes whose only case is the default.
    assert_eq!(
        read("switch_else_only", "switch_opcodes.bin").as_deref(),
        Some(r#"{"opcode":83,"prim_byte":102,"indicator":"6f6f6261","ut":{"value":"72004942"}}"#)
    );
    // Records up to one that is the last of those read first: the last
    // is of no byte, and stands before the byte that ends it.
    assert_eq!(
        read("repeat_until_term_bytes", "repeat_until_process.bin").as_deref(),
        Some(r#"{"records1":["e8ba",""],"records2":["aa","fa9eb8aa"],"records3":["aaaa",""]}"#)
    );
    let held = read("repeat_until_term_struct", "repeat_until_process.bin");
    let held = held.expect("the file of the suite");
    assert!(
        held.ends_with(r#""records3":[{"value":"aaaa"},{"value":""}]}"#),
        "{held}"
    );
    // The digits of four bytes written out and joined, and a string with
    // a number and a string inside, in descriptions written for this
    // test, on the files that the suite reads with `bcd_user_type_be` and
    // `expr_fstring_0`.
    let digits: String = (1..=8)
        .map(|digit| {
            let (byte, shift) = ((digit + 1) / 2, 4 * (digit % 2));
            format!("      d{digit}:\n        value: (b{byte} >> {shift}) & 15\n")
        })
        .collect();
    let joined: Vec<String> = (1..=8).map(|digit| format!("d{digit}.to_s")).collect();
    let bytes: String = (1..=4)
        .map(|byte| format!("      - id: b{byte}\n        type: u1\n"))
        .collect();
    let source = described_in(
        "ASCII",
        &format!(
            "seq:\n  - id: ltr\n    type: digits\n  - id: same\n    size: 0\n    if: 'ltr.as_str == \"12345678\"'\n  - id: other\n    size: 0\n    if: 'ltr.as_str == \"12345679\"'\n  - id: rest\n    size-eos: true\ntypes:\n  digits:\n    seq:\n{bytes}    instances:\n{digits}      as_str:\n        value: {}\n",
            joined.join(" + ")
        ),
    );
    let input = std::fs::read(kaitai.join("tests/src/bcd_user_type_be.bin")).unwrap();
    let data = agreed(&parsers(&source), &input).expect("twelve bytes");
    let digits = r#""b4":120,"d1":1,"d2":2,"d3":3,"d4":4,"d5":5,"d6":6,"d7":7,"d8":8,"#;
    let digits = format!(r#"{digits}"as_str":"12345678"}},"same":"","rest":"#);
    assert!(data.contains(&digits), "{data}");
    let source = described_in(
        "ASCII",
        "seq:\n  - id: seq_str\n    type: str\n    size: 5\n  - id: seq_int\n    type: u1\n  - id: int\n    size: 0\n    if: 'f\"abc={seq_int}\" == \"abc=97\"'\n  - id: str\n    size: 0\n    if: 'f\"abc={seq_str}\" == \"abc=foo|b\"'\n  - id: other\n    size: 0\n    if: 'f\"abc={seq_int}\" == \"abc=foo|b\"'\n  - id: rest\n    size-eos: true\n",
    );
    let input = std::fs::read(kaitai.join("tests/src/term_strz.bin")).unwrap();
    let data = agreed(&parsers(&source), &input).expect("twelve bytes");
    assert!(
        data.starts_with(r#"{"seq_str":"foo|b","seq_int":97,"int":"","str":"","rest":"#),
        "{data}"
    );
    // What the suite says of that file, in a description written for
    // this test: one byte, then three, and how they stand.
    let source = described_in(
        "ASCII",
        &format!(
            "seq:\n  - id: b\n    size: 1\n  - id: a\n    size: 3{RELATIONS}  - id: low\n    size: 0\n    if: a < ack2\n  - id: high\n    size: 0\n    if: hi_val > a\ninstances:\n  ack2:\n    value: '[65, 67, 75, 50]'\n  hi_val:\n    value: '[0x90, 67]'\n"
        ),
    );
    let input = std::fs::read(kaitai.join("tests/src/fixed_struct.bin")).unwrap();
    let data = agreed(&parsers(&source), &input).expect("four bytes");
    assert!(data.starts_with(r#"{"b":"50","a":"41434b","#), "{data}");
    assert_eq!(relations(&data), expected(Ordering::Less));
    let computed = r#""ack2":"41434b32","hi_val":"9043"}"#;
    let end = format!(r#","low":"","high":"",{computed}"#);
    assert!(data.ends_with(&end), "{data}");
}

/// The parsers of a description of the gallery, and a file of the corpus
/// for its type: nothing without the gallery and the store of the corpus.
fn of_corpus(description: &str, file: &str) -> Option<([Parser; 3], Vec<u8>)> {
    let kaitai = kaitai()?;
    let Some(store) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return None;
    };
    let formats = kaitai.join("formats");
    let description = formats.join(description);
    let parsers = Engine::ALL.map(|engine| {
        Parser::load(&description, &formats, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    Some((parsers, std::fs::read(store.join(file)).unwrap()))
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
