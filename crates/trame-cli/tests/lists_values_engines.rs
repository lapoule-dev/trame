//! Floats, lists of numbers, choices and computed cases, read by every
//! engine: compiled code gives the data that the reference engine gives,
//! and what a plan decides with an expression is what the data says the
//! expression is, on files of every kind.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library =
        Library::alone(import(source).unwrap_or_else(|error| panic!("{error}\n{source}")));
    Engine::ALL.map(|engine| {
        Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// The data of these bytes, which every engine gives with the same
/// fields. Nothing when they do not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers.each_ref();
    let fields = first.fields(input);
    let data = first.data(input).unwrap().map(|data| data.json);
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(other.fields(input), fields, "{engine:?} on {input:02x?}");
        let of_it = other.data(input).unwrap().map(|data| data.json);
        assert_eq!(of_it, data, "{engine:?} on {input:02x?}");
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

    fn below(&mut self, most: u64) -> u64 {
        self.next() % most
    }

    /// A float of four bytes: small ones for the most part, and now and
    /// then an edge or what is no number.
    fn single(&mut self) -> f32 {
        const EDGES: [f32; 6] = [0.0, -0.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 1e30];
        match self.below(8) {
            0 => EDGES[self.below(6) as usize],
            _ => (self.below(12) as f32 - 4.0) / 2.0,
        }
    }

    /// The bytes that [`FIELDS`] reads: small numbers that meet often.
    fn input(&mut self) -> Vec<u8> {
        let mut input = vec![self.below(4) as u8, self.below(4) as u8];
        input.extend((self.below(9) as i16 - 4).to_le_bytes());
        for _ in 0..3 {
            input.extend(self.single().to_le_bytes());
        }
        input.extend((0..3).map(|_| self.below(5) as u8));
        input.push(self.below(3) as u8);
        input.extend((0..6).map(|_| self.below(4) as u8));
        input
    }
}

/// Two small numbers, one with a sign, a float, two more in an array,
/// three bytes, and as many small numbers as a count says.
const FIELDS: &str = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: m, type: u1}
  - {id: s, type: s2}
  - {id: f, type: f4}
  - {id: a, type: f4, repeat: expr, repeat-expr: 2}
  - {id: b, size: 3}
  - {id: many, type: u1}
  - {id: u, type: u1, repeat: expr, repeat-expr: many}
";

/// A description whose last field is there when a condition holds, and
/// whose data says what that condition is.
fn deciding(cond: &str) -> String {
    let cond = cond.replace('\'', "''");
    format!(
        "{FIELDS}  - {{id: there, size: 0, if: '{cond}'}}
instances:
  is: {{value: '{cond}'}}
"
    )
}

/// Holds what each condition decides in a plan to what the data says it
/// is, on so many files. How many of them it was true on, false on, and
/// no match on: a condition that is always the same tries nothing.
fn decided(conds: &[&str], files: usize) {
    let mut drawn = Drawn(0x1234_5678_9abc_def1);
    for cond in conds {
        let parsers = parsers(&deciding(cond));
        let mut seen = [0; 3];
        for _ in 0..files {
            let input = drawn.input();
            let place = match agreed(&parsers, &input) {
                None => 2,
                Some(data) => {
                    let there = data.contains(r#""there":"""#);
                    let said = match there {
                        true => r#""is":true"#,
                        false => r#""is":false"#,
                    };
                    assert!(data.contains(said), "{cond} on {input:02x?}: {data}");
                    usize::from(!there)
                }
            };
            seen[place] += 1;
        }
        assert!(seen[0] > 0 && seen[1] > 0, "{cond}: {seen:?}");
    }
}

#[test]
fn floats_of_arrays_and_of_lists_are_what_the_data_says() {
    decided(
        &[
            "a.max > f",
            "a.min <= f",
            "a.max.to_i == 1 or a.min < 0",
            "n < 2 and a.max == a.first",
            "[f, n].max == f",
            "[f, 0.5, s].min == s",
            "[1.5, 2.5][n] > f",
            "[f, 6 % n, 0].first > 0",
            "[s, f][n % 2] / 2 < 1",
            "[f, a.first, a.last].max > 2",
            "[f, 1.5].size > n",
        ],
        400,
    );
}
