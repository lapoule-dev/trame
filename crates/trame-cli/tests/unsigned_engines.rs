//! Numbers of eight bytes without a sign in every engine: compiled code
//! finds the fields and the data that the reference engine finds, on
//! numbers on both sides of `2^63`, in files that match and in files that
//! do not.
//!
//! The descriptions and the bytes of Kaitai's test suite are read from
//! their submodule when it is there. The other descriptions are written
//! for this file.

use std::fs;
use std::path::{Path, PathBuf};

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library::alone(import(source).unwrap());
    Engine::ALL.map(|engine| {
        Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// How far these bytes are read and their data, which every engine gives
/// with the same fields: nothing when they do not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<(usize, String)> {
    let [first, others @ ..] = parsers.each_ref();
    let fields = first.fields(input);
    let data = first.parse(input).unwrap();
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(other.fields(input), fields, "{engine:?} on {input:02x?}");
        assert_eq!(
            other.parse(input).unwrap(),
            data,
            "{engine:?} on {input:02x?}"
        );
    }
    data
}

struct Drawn(u64);

impl Drawn {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    /// 64 bits that are often near an edge of what they hold, with a sign
    /// or without, and often small.
    fn word(&mut self) -> u64 {
        const EDGES: [u64; 6] = [0, 10, 1 << 32, 1 << 63, u64::MAX / 3, u64::MAX];
        let near = EDGES[(self.next() % 6) as usize].wrapping_add(self.next() % 5);
        match self.next() % 6 {
            0 => self.next() << 16 | self.next(),
            1 | 2 => self.next() % 9,
            _ => near.wrapping_sub(2),
        }
    }

    /// The bytes of a file: `layout` says what each part is, and a few
    /// more follow, or the last are missing.
    fn input(&mut self, layout: &str) -> Vec<u8> {
        let mut input = Vec::new();
        for part in layout.chars() {
            match part {
                'w' => input.extend(self.word().to_le_bytes()),
                'n' => input.push((self.next() % 4) as u8),
                _ => unreachable!("{part}"),
            }
        }
        match self.next() % 8 {
            0 => {
                let less = input.len() - (self.next() % 3) as usize;
                input.truncate(less);
            }
            more => input.extend((1..more + 4).map(|byte| byte as u8)),
        }
        input
    }
}

const HEAD: &str = "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  \
                    - id: b\n    type: u8\n  - id: c\n    type: s8\n";

/// One description for each place where the sign of a number matters, with
/// the layout of the bytes it reads.
fn descriptions() -> Vec<(&'static str, String)> {
    let after = |more: &str| ("www", format!("{HEAD}{more}"));
    vec![
        // Compared with one another, and with a number that has a sign.
        after(
            "  - id: x\n    size: '(a < b ? 1 : 0) + (a <= c ? 2 : 0) + (c < b ? 1 : 0)'\n  \
             - id: y\n    size: '(a == c or b != c) ? 1 : 0'\n",
        ),
        // Divided and shifted, by a number without a sign or with one.
        after(
            "  - id: x\n    size: 'a / b > 3 ? 1 : 0'\n  - id: y\n    size: a % (b + 1) & 1\n  \
             - id: z\n    size: '(a / c < 0 ? 1 : 0) + (c % a > 2 ? 1 : 0)'\n",
        ),
        after("  - id: x\n    size: '(a >> (b & 63)) & 1 + (b >> 62)'\n"),
        // What 64 bits do not hold, looked at in full.
        after(
            "  - id: x\n    size: '(a - b < 0 ? 1 : 0) + (a + b > 0xffff_ffff_ffff_ffff ? 1 : 0)'\n  \
             - id: y\n    size: '(a * b > a ? 1 : 0) + (-a < c ? 1 : 0)'\n  - id: z\n    \
             size: '((a - b) / 3 > 5 ? 1 : 0) + ((a - b) >> 3 < 0 ? 1 : 0)'\n",
        ),
        // Made a float and a narrower number.
        after(
            "  - id: x\n    size: '(a * 0.5 > b ? 1 : 0) + (c + 0.5 > a ? 1 : 0)'\n  \
             - id: y\n    size: 'b < 200 ? b.as<u1> & 3 : 1'\n  - id: z\n    size: a.as<s1> & 1\n",
        ),
        // What a field must be.
        (
            "wwwww",
            format!(
                "{HEAD}  - id: d\n    type: u8\n    valid:\n      min: a\n  - id: e\n    \
                 type: s8\n    valid:\n      max: b\n"
            ),
        ),
        (
            "wn",
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n    valid:\n      \
             any-of: [1, 2, 3, 0x8000000000000000, 0xffffffffffffffff, -2]\n  - id: n\n    \
             type: u1\n"
                .into(),
        ),
        // A choice made on it, and one of numbers of both kinds.
        after(
            "  - id: x\n    type:\n      switch-on: a\n      cases:\n        -1: u1\n        \
             1: u2\n        0x8000000000000000: u1\n        0xffffffffffffffff: u4\n",
        ),
        (
            "nw",
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: k\n    type: u1\n  - id: a\n    \
             type:\n      switch-on: k\n      cases:\n        0: u8\n        1: s8\n        \
             2: u8be\n        3: s8be\n  - id: x\n    size: '(a > 5 ? 1 : 0) + (a / 2 < 0 ? 2 : 0)'\n"
                .into(),
        ),
        // A size, a count and a place.
        after("  - id: x\n    size: a\n  - id: y\n    type: u1\n    repeat: expr\n    repeat-expr: b\n"),
        (
            "ww",
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n  - id: b\n    \
             type: u8\n  - id: x\n    size: 'v > 3 ? 1 : 2'\ninstances:\n  v:\n    \
             pos: a\n    type: u8\n  w:\n    value: a - _io.pos\n"
                .into(),
        ),
        // Handed to a structure, and given back by one.
        after(
            "  - id: x\n    type: part(a, b - 1, c)\n  - id: y\n    \
             size: '(x.less < 0 ? 1 : 0) + (x.half > 5 ? 1 : 0)'\ntypes:\n  part:\n    \
             params:\n      - id: p\n        type: u8\n      - id: q\n        type: u8\n      \
             - id: r\n        type: s8\n    seq:\n      - id: said\n        \
             size: 'p > q ? 1 : 2'\n    instances:\n      less:\n        value: q - p\n      \
             half:\n        value: (r - q) / 2 + p\n",
        ),
        // An element, the least, the greatest, and one that ends an array.
        (
            "wwwn",
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n    repeat: expr\n    \
             repeat-expr: 3\n  - id: n\n    type: u1\n  - id: x\n    \
             size: '(a.max > 5 ? 1 : 0) + (a.min > 5 ? 1 : 0) + (a[n] > a.first ? 1 : 0)'\n  \
             - id: y\n    size: 'a.last / 2 > [a[0], -5].min ? 1 : 0'\n"
                .into(),
        ),
        (
            "wwww",
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: a\n    type: u8\n    repeat: until\n    \
             repeat-until: _ > 100\n  - id: x\n    size: 'a.last % 3'\n"
                .into(),
        ),
        // Written as a text.
        after(
            "  - id: x\n    size: 'a.to_s == \"18446744073709551615\" ? 1 : 0'\n  - id: y\n    \
             size: '(\"n\" + (b - 1).to_s == \"n-1\" or b > 3) ? 1 : 0'\n",
        ),
    ]
}

#[test]
fn compiled_code_reads_numbers_without_a_sign_as_the_reference_engine_does() {
    let mut drawn = Drawn(0x3c6e_f372_fe94_f82b);
    for (layout, source) in descriptions() {
        let parsers = parsers(&source);
        let [tiered, compiled, reference] = &parsers;
        assert!(compiled.compiled() && !reference.compiled());
        let (mut matched, mut unmatched) = (0, 0);
        for _ in 0..1500 {
            let input = drawn.input(layout);
            match agreed(&parsers, &input) {
                Some(_) => matched += 1,
                None => unmatched += 1,
            }
        }
        // Both ways are met: files that match, and files that do not.
        assert!(
            matched >= 30 && unmatched >= 30,
            "{matched} {unmatched}\n{source}"
        );
        // By then the default engine runs compiled code too.
        tiered.expect(1 << 30);
        let input = drawn.input(layout);
        agreed(&parsers, &input);
    }
}

#[test]
fn every_engine_gives_the_answer_that_is_expected_past_the_sign() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: a
    type: u8
  - id: more
    size: 'a > 5 ? 1 : 0'
  - id: half
    size: 'a / 2 == 9223372036854775807 ? 1 : 0'
  - id: last
    size: 'a % 10 == 5 ? 1 : 0'
  - id: text
    size: 'a.to_s == \"18446744073709551615\" ? 1 : 0'
  - id: under
    size: '-a < -5 ? 1 : 0'
";
    let parsers = parsers(source);
    let of = |value: u64| {
        let input = [&value.to_le_bytes()[..], b"abcde"].concat();
        agreed(&parsers, &input).unwrap()
    };
    assert_eq!(
        of(u64::MAX),
        (
            13,
            r#"{"a":18446744073709551615,"more":"61","half":"62","last":"63","text":"64","under":"65"}"#
                .into()
        )
    );
    assert_eq!(of(25).0, 8 + 3);
    assert_eq!(of(4).0, 8);
}

/// The directory of Kaitai's test suite, when it is there.
fn suite() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !root.join("formats").is_dir() {
        eprintln!("skipped: no test suite of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(root)
}

#[test]
fn every_engine_reads_the_greatest_numbers_of_the_suite() {
    let Some(suite) = suite() else { return };
    let formats = suite.join("formats");
    let read = |name: &str| {
        let parsers = Engine::ALL.map(|engine| {
            let description = formats.join(format!("{name}.ksy"));
            Parser::load(&description, &formats, engine).unwrap_or_else(|error| panic!("{error}"))
        });
        let input = fs::read(suite.join(format!("src/{name}.bin"))).unwrap();
        agreed(&parsers, &input).map(|(_, data)| data)
    };
    let named = read("enum_long_range_u").expect("a match");
    assert!(
        named.contains(r#"{"name":"long_max","value":18446744073709551615}"#),
        "{named}"
    );
    let named = read("enum_long_range_s").expect("a match");
    assert!(
        named.contains(r#""value":-9223372036854775808}"#),
        "{named}"
    );

    // The greatest number of each size in a file of the suite, and the
    // least and the greatest with a sign after them: each is asked for as
    // what it is, and a byte that the file does not have is wanted when it
    // is not.
    let Ok(input) = fs::read(suite.join("src/integers_min_max.bin")) else {
        panic!("the suite has the file of integers_min_max");
    };
    let source = |asked: &[&str]| {
        let mut source = String::from("meta:\n  id: t\nseq:\n");
        for (name, sign) in [("low", 'u'), ("high", 'u'), ("least", 's'), ("most", 's')] {
            for (size, order) in [
                (1, ""),
                (2, "le"),
                (4, "le"),
                (8, "le"),
                (2, "be"),
                (4, "be"),
                (8, "be"),
            ] {
                source += &format!("  - id: {name}{size}{order}\n    type: {sign}{size}{order}\n");
            }
        }
        for (index, asked) in asked.iter().enumerate() {
            source += &format!("  - id: v{index}\n    size: '({asked}) ? 0 : 1'\n");
        }
        source
    };
    let asked = [
        "high8le == 18446744073709551615",
        "high8le > high4le",
        "high8le > most8le",
        "high8be / 2 == most8be",
        "high8be % 10 == 5",
        "high8le >> 1 == most8le",
        "high8le != least1",
        "least8le < low8le",
        "least8be == -9223372036854775808",
        "high8le + least8le == most8le",
        "high8be - most8be - 1 == most8be",
        "high8le.to_s == \"18446744073709551615\"",
    ];
    let whole = agreed(&parsers(&source(&asked)), &input);
    assert_eq!(whole.map(|(end, _)| end), Some(input.len()));
    // Each of them is looked at.
    for index in 0..asked.len() {
        let not = format!("not ({})", asked[index]);
        let mut other = asked;
        other[index] = &not;
        assert_eq!(agreed(&parsers(&source(&other)), &input), None, "{not}");
    }
}
