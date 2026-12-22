//! Bit fields read by both engines: compiled code finds the fields and the
//! data that the reference engine finds, in files that match and in files
//! that do not.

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

    /// Bytes whose first one is small: it is a count, a condition or the
    /// value that chooses a type.
    fn input(&mut self, len: usize) -> Vec<u8> {
        let mut input: Vec<u8> = (0..len).map(|_| self.next() as u8).collect();
        if let Some(first) = input.first_mut() {
            *first %= 5;
        }
        input
    }
}

/// One description for each way a bit field is placed by a value.
const DESCRIPTIONS: [&str; 10] = [
    // Under a condition, from the highest bit and from the lowest.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type: b3\n    if: n == 1\n  \
     - id: b\n    type: b7\n    if: n != 2\n  - id: c\n    type: b12\n",
    "meta:\n  id: t\n  bit-endian: le\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type: b3\n    \
     if: n == 1\n  - id: b\n    type: b7\n    if: n != 2\n  - id: c\n    type: b12\n",
    // A byte that is read or not between two bit fields.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type: b4\n  - id: b\n    \
     type: u1\n    if: n == 1\n  - id: c\n    type: b4\n    valid:\n      max: 11\n",
    // Repeated a number of times, with what is checked of each element.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type: b3\n    repeat: expr\n    \
     repeat-expr: n + 1\n    valid:\n      max: 6\n  - id: z\n    type: u1\n    if: a[n] == 5\n",
    // To the end of the stream, and up to a value.
    "meta:\n  id: t\n  bit-endian: le\nseq:\n  - id: n\n    type: b4\n  - id: a\n    type: b4\n    \
     repeat: eos\n",
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type: b5\n    repeat: until\n    \
     repeat-until: _ == n or _index == 9\n  - id: rest\n    type: b6\n",
    // In a choice of types, once and for each element.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type:\n      switch-on: n\n      \
     cases:\n        0: b4\n        1: u2be\n        2: b12\n  - id: b\n    type: b4\n",
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type:\n      switch-on: n\n      \
     cases:\n        0: b4\n        1: u1\n        _: b6\n    repeat: expr\n    repeat-expr: 3\n",
    // Into a ninth byte, and what a stream says between two bit fields.
    "meta:\n  id: t\n  bit-endian: le\nseq:\n  - id: n\n    type: b3\n  - id: wide\n    \
     type: b64\n    valid:\n      expr: _ != 0\n  - id: c\n    type: b5\n    if: _io.pos == 9\n",
    // A structure of the same stream that may end inside a byte.
    "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: p\n    type: pair\n    repeat: expr\n    \
     repeat-expr: 2\n  - id: last\n    type: b4\n    if: not _io.eof\ntypes:\n  pair:\n    seq:\n      \
     - id: f\n        type: b1\n      - id: a\n        type: b7\n        if: f\n      - id: b\n        \
     type: b3\n        if: not f\n",
];

#[test]
fn compiled_code_reads_bit_fields_as_the_reference_engine_does() {
    let mut drawn = Drawn(0x9e37_79b9_7f4a_7c15);
    for source in DESCRIPTIONS {
        let compiled = parser(source, Engine::Compiled);
        let reference = parser(source, Engine::Reference);
        assert!(compiled.compiled() && !reference.compiled());
        let (mut matched, mut unmatched) = (0, 0);
        for round in 0..300 {
            let input = drawn.input(round % 13);
            let fields = reference.fields(&input);
            assert_eq!(compiled.fields(&input), fields, "{source}{input:02x?}");
            let data = reference.parse(&input);
            assert_eq!(compiled.parse(&input), data, "{source}{input:02x?}");
            match data.unwrap() {
                Some(_) => matched += 1,
                None => unmatched += 1,
            }
        }
        // Both ways are met: files that match, and files that do not.
        assert!(
            matched >= 20 && unmatched >= 20,
            "{matched} {unmatched}\n{source}"
        );
    }
}
