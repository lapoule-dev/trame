//! Descriptions that need more than a plan once allowed, read by both
//! engines: a type that keeps more than sixteen values, one that gives as
//! many back, and numbers nested more than thirty-two deep. Compiled code
//! finds the fields and the data that the reference engine finds, in files
//! that match and in files that do not.

use trame_cli::{Engine, Parser};
use trame_core::lower::MAX_KEPT;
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

/// `count` lengths of one byte each, then a body of each length: the type
/// keeps every length until its body is read.
fn keeping(count: usize) -> String {
    let mut source = String::from("meta:\n  id: t\nseq:\n");
    for at in 0..count {
        source += &format!("  - id: len{at}\n    type: u1\n");
    }
    for at in 0..count {
        source += &format!("  - id: body{at}\n    size: len{at}\n");
    }
    source
}

/// Two types that each read a `header` and ask it for half of `count`
/// values, one for the size of each of their bodies. The header reads one
/// byte and gives `count` values to its callers together.
fn giving(count: usize) -> String {
    let asking = |name: &str, values: std::ops::Range<usize>| {
        let mut source = format!("  {name}:\n    seq:\n      - id: header\n        type: header\n");
        for at in values {
            source += &format!("      - id: body{at}\n        size: header.v{at}\n");
        }
        source
    };
    let mut source = String::from(
        "meta:\n  id: t\nseq:\n  - id: one\n    type: one\n  - id: two\n    type: two\ntypes:\n",
    );
    source += &asking("one", 0..count / 2);
    source += &asking("two", count / 2..count);
    source += "  header:\n    seq:\n      - id: n\n        type: u1\n    instances:\n";
    for at in 0..count {
        source += &format!("      v{at}:\n        value: (n + {at}) % 3\n");
    }
    source
}

/// A number written seven bits a byte, lowest first, as long as the high
/// bit of a byte is set and over `count` bytes at most, then as many bytes
/// as the number says. Each value is that of its byte and of the value
/// after it, so the first one holds them all, one inside the other.
fn groups(count: usize) -> String {
    let mut source = String::from("meta:\n  id: t\nseq:\n  - id: b0\n    type: u1\n");
    for at in 1..count {
        let before = at - 1;
        source += &format!("  - id: b{at}\n    type: u1\n    if: b{before} & 128 != 0\n");
    }
    source += "  - id: x\n    size: v0\ninstances:\n";
    for at in 0..count - 1 {
        let next = at + 1;
        source += &format!(
            "  v{at}:\n    value: '(b{at} & 127) + ((b{at} & 128) == 0 ? 0 : (v{next} << 7))'\n"
        );
    }
    let last = count - 1;
    source + &format!("  v{last}:\n    value: b{last} & 127\n")
}

/// Bytes for [`keeping`]: small lengths, so that the bodies they size fit
/// in what follows, or do not by a little.
fn sized(drawn: &mut Drawn, count: usize) -> Vec<u8> {
    let most = [1, 2, 3, 3, 3, 250][drawn.below(6)];
    let mut input: Vec<u8> = (0..count).map(|_| drawn.below(most) as u8).collect();
    let needed: usize = input.iter().map(|byte| *byte as usize).sum();
    let room = match drawn.below(4) {
        0 => needed.saturating_sub(1 + drawn.below(3)),
        1 => needed / 2,
        2 => 3 * count,
        _ => needed + drawn.below(2),
    };
    input.extend((0..room).map(|_| drawn.next() as u8));
    input
}

/// Bytes for [`giving`]: any, fewer than its bodies take or as many as
/// they may take at most, two bytes for each value and the two headers.
fn headed(drawn: &mut Drawn, count: usize) -> Vec<u8> {
    let len = match drawn.below(2) {
        0 => drawn.below(count),
        _ => 2 * count + 2 + drawn.below(3),
    };
    (0..len).map(|_| drawn.next() as u8).collect()
}

/// Bytes for [`groups`]: a number written over a few bytes, then about as
/// many bytes as it says.
fn numbered(drawn: &mut Drawn) -> Vec<u8> {
    let bytes = 1 + drawn.below(4).min(drawn.below(12));
    let mut input: Vec<u8> = (0..bytes).map(|_| 0x80 | drawn.below(4) as u8).collect();
    input[bytes - 1] &= 0x7f;
    let said = (input.iter().rev()).fold(0, |value, byte| (value << 7) + (*byte as usize & 127));
    let room = match drawn.below(3) {
        0 => said.saturating_sub(1),
        _ => said.min(1 << 16) + drawn.below(2),
    };
    input.extend((0..room.min(1 << 16)).map(|_| drawn.next() as u8));
    input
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

#[test]
fn compiled_code_keeps_and_gives_back_as_many_values_as_the_reference_engine() {
    let mut drawn = Drawn(0x9e37_79b9_7f4a_7c15);
    for count in [17, 18, 24, 31, MAX_KEPT] {
        let lengths: Vec<Vec<u8>> = (0..60).map(|_| sized(&mut drawn, count)).collect();
        let headers: Vec<Vec<u8>> = (0..60).map(|_| headed(&mut drawn, count)).collect();
        for (source, inputs) in [(keeping(count), lengths), (giving(count), headers)] {
            let (matched, unmatched) = alike(&source, &inputs);
            // Both ways are met: files that match, and files that do not.
            assert!(
                matched >= 10 && unmatched >= 10,
                "{count}: {matched} {unmatched}"
            );
        }
    }
}

#[test]
fn compiled_code_reads_a_type_that_keeps_many_values_as_the_data_says() {
    // Eighteen lengths, as the header of an archive may hold, and the
    // eighteen bodies they size.
    let source = keeping(18);
    let lens: Vec<u8> = (0..18).map(|at| at % 3).collect();
    let input = [lens, b"abcdefghijklmnopqr".to_vec()].concat();
    for engine in [Engine::Reference, Engine::Compiled] {
        let (end, data) = parser(&source, engine).parse(&input).unwrap().unwrap();
        assert_eq!(end, 36);
        assert!(
            data.starts_with(r#"{"len0":0,"len1":1,"len2":2,"len3":0,"#),
            "{data}"
        );
        assert!(data.contains(r#""len17":2,"body0":"#), "{data}");
        // Each body holds the bytes its own length says.
        let bodies = data.split(r#""body"#).count() - 1;
        assert_eq!(bodies, 18, "{data}");
    }
}

#[test]
fn compiled_code_works_out_numbers_that_nest_deep_as_the_reference_engine() {
    let mut drawn = Drawn(0x006c_696d_6974);
    let source = groups(10);
    let mut inputs: Vec<Vec<u8>> = (0..200).map(|_| numbered(&mut drawn)).collect();
    // Ten bytes that all say another follows: the tenth is the last.
    inputs.push([vec![0x80; 10], vec![0; 4]].concat());
    inputs.push(vec![0x80; 9]);
    inputs.push(Vec::new());
    let (matched, unmatched) = alike(&source, &inputs);
    assert!(matched >= 40 && unmatched >= 40, "{matched} {unmatched}");
}
