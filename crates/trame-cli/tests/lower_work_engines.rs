//! Descriptions whose plans were once a power of their lines to write,
//! read by both engines: conditions that follow one another, each the else
//! side of the one before, and values that each name the next several
//! times. Compiled code finds the fields and the data that the reference
//! engine finds, in files that match and in files that do not.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

fn parser(source: &str, engine: Engine) -> Parser {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

struct Drawn(u64);

impl Drawn {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

/// Both engines read each input alike. Gives how many inputs matched and
/// how many did not.
fn alike(source: &str, inputs: &[Vec<u8>]) -> (usize, usize) {
    let compiled = parser(source, Engine::Compiled);
    let reference = parser(source, Engine::Reference);
    assert!(compiled.compiled() && !reference.compiled());
    assert_eq!(compiled.unread(), [""; 0]);
    let (mut matched, mut unmatched) = (0, 0);
    for input in inputs {
        let fields = reference.fields(input);
        assert_eq!(compiled.fields(input), fields, "{input:02x?}");
        let data = reference.parse(input);
        assert_eq!(compiled.parse(input), data, "{input:02x?}");
        match data.unwrap() {
            Some(_) => matched += 1,
            None => unmatched += 1,
        }
    }
    (matched, unmatched)
}

/// One type that reads a byte `n`, then as many bytes as this expression
/// says.
fn sized(size: &str) -> String {
    format!("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: x\n    size: '{size}'\n")
}

/// A length chosen by `count` conditions, each the else side of the one
/// before: `n == 1 ? 2 : n == 2 ? 3 : ... : count + 2`.
fn else_ifs(count: usize) -> String {
    let mut size = String::new();
    for at in 1..=count {
        size += &format!("n == {at} ? {} : ", at + 1);
    }
    sized(&format!("{size}{}", count + 2))
}

/// Every first byte, each followed by as many bytes as were drawn: files
/// long enough for what the byte asks, and files that are not.
fn files(drawn: &mut Drawn, most: usize) -> Vec<Vec<u8>> {
    let file = |n: u8, drawn: &mut Drawn| {
        let length = drawn.below(most);
        let mut input = vec![n];
        input.extend((0..length).map(|_| drawn.next() as u8));
        input
    };
    let mut inputs: Vec<Vec<u8>> = (0..=255).map(|n| file(n, drawn)).collect();
    inputs.extend((0..=255).map(|n| file(n, drawn)));
    inputs.push(Vec::new());
    inputs
}

#[test]
fn compiled_code_reads_conditions_that_follow_one_another_as_the_reference_engine() {
    let mut drawn = Drawn(0x9e37_79b9_7f4a_7c15);
    // Thirty-one is the most that an expression holds.
    for count in [1, 8, 16, 31] {
        let (matched, unmatched) = alike(&else_ifs(count), &files(&mut drawn, 2 * count + 4));
        // Both ways are met: files that match, and files that do not.
        assert!(
            matched >= 100 && unmatched >= 100,
            "{count}: {matched} {unmatched}"
        );
    }
}

#[test]
fn compiled_code_reads_conditions_nested_on_every_side_as_the_reference_engine() {
    let chain = |from: usize| {
        let ifs = |at: usize| format!("n == {} ? {} : ", from + at, at + 1);
        format!("({}9)", (0..12).map(ifs).collect::<String>())
    };
    let nested = format!("{} == 9 ? {} : {}", chain(0), chain(20), chain(40));
    let within = "(n > 9 ? n < 20 : n == 4) ? (n > 15 ? 1 : 2) : (n > 100 ? n - 100 : 3)";
    // A number where a condition is expected: neither 0 nor 1.
    let number = "n ? 10 : 2 + 1 + 1";
    let mut drawn = Drawn(0x2545_f491_4f6c_dd1d);
    for (size, most) in [(nested.as_str(), 20), (within, 40), (number, 1600)] {
        let (matched, unmatched) = alike(&sized(size), &files(&mut drawn, most));
        assert!(
            matched >= 100 && unmatched >= 100,
            "{size}: {matched} {unmatched}"
        );
    }
}

/// A field whose length is the first of `length` values, each written as
/// `shape` with the next one for `V`, and the field `n` in the last.
fn chain(length: usize, shape: &str) -> String {
    let mut source = sized("v0") + "instances:\n";
    for at in 0..length {
        let next = match at + 1 == length {
            true => "n".to_string(),
            false => format!("v{}", at + 1),
        };
        source += &format!("  v{at}:\n    value: '{}'\n", shape.replace('V', &next));
    }
    source
}

#[test]
fn compiled_code_reads_chains_of_values_as_the_reference_engine() {
    let mut drawn = Drawn(0x9e37_79b9_7f4a_7c15);
    // Each value is the next one, named three times and five: the longest
    // chains that an expression follows, kept in slots on the way, and
    // short ones that are written out.
    let chains = [
        ("V + V - V", 3),
        ("V + V - V", 21),
        ("V ^ V ^ V ^ V ^ V", 3),
        ("V ^ V ^ V ^ V ^ V", 12),
        // Twice the low bits of the next one, then half of it.
        ("((V & 127) + (V & 127)) / 2", 12),
    ];
    for (shape, length) in chains {
        let (matched, unmatched) = alike(&chain(length, shape), &files(&mut drawn, 300));
        assert!(
            matched >= 100 && unmatched >= 100,
            "{shape}: {matched} {unmatched}"
        );
    }
    // Each value is the next one five times over: 5^12 times the field,
    // which no file holds unless it is 0.
    let files: Vec<Vec<u8>> = (0..=255).map(|n| vec![n, 1, 2, 3]).collect();
    let (matched, unmatched) = alike(&chain(12, "V + V + V + V + V"), &files);
    assert_eq!((matched, unmatched), (1, 255));
}

#[test]
fn compiled_code_reads_a_value_kept_before_a_field_as_the_reference_engine() {
    // 65 times the low two bits of `n`: heavy enough to be kept in a
    // slot before the first field that names it.
    fn sum(of: &str, count: usize) -> String {
        match count {
            1 => of.to_string(),
            _ => format!("({} + {})", sum(of, count / 2), sum(of, count - count / 2)),
        }
    }
    let w = format!("instances:\n  w:\n    value: '{}'\n", sum("(n & 3)", 65));
    // Each with how many files at least do not match: the last one reads
    // nothing unless the value is 65.
    let fields = [
        ("  - id: x\n    size: w\n  - id: y\n    size: w\n", 20),
        (
            "  - id: x\n    size: w\n    if: n > 200\n  - id: y\n    size: w\n",
            20,
        ),
        (
            "  - id: x\n    size: w - 64\n    if: w == 65\n    repeat: expr\n    repeat-expr: w - 63\n",
            1,
        ),
    ];
    let mut drawn = Drawn(0x2545_f491_4f6c_dd1d);
    for (seq, least) in fields {
        let source = format!("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n{seq}{w}");
        let (matched, unmatched) = alike(&source, &files(&mut drawn, 500));
        assert!(
            matched >= 100 && unmatched >= least,
            "{seq}: {matched} {unmatched}"
        );
    }
    // Read at a position by two instances: both are in every file that
    // holds them.
    let placed = "  at:\n    pos: w - 64\n    size: w\n  next:\n    pos: 1\n    size: w\n";
    let source = format!("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n{w}{placed}");
    let compiled = parser(&source, Engine::Compiled);
    let reference = parser(&source, Engine::Reference);
    assert_eq!(compiled.unread(), [""; 0]);
    for input in files(&mut drawn, 500) {
        assert_eq!(
            compiled.fields(&input),
            reference.fields(&input),
            "{input:02x?}"
        );
        assert_eq!(
            compiled.parse(&input),
            reference.parse(&input),
            "{input:02x?}"
        );
    }
}
