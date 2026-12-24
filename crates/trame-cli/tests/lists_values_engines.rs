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

#[test]
fn lists_are_compared_as_the_data_says() {
    decided(
        &[
            "[n, m] == [2, 1]",
            "[n, m] != [m, n]",
            "[n, m, 2] < [m, n, s]",
            "[n, s] <= [n, m]",
            "[s, 300] > [m, 300]",
            "[n, m + 1] >= [2]",
            "[f, n] == [0.5, m]",
            "[f, n] < [a.first, m]",
            "[n, 1.5] >= [f, f]",
            "[n, 6 / m] == [1, 2] or m == 3",
        ],
        400,
    );
}

#[test]
fn a_byte_is_where_the_data_says() {
    decided(
        &[
            "b.index_of(2) == 1",
            "b.index_of(n) >= 0",
            "b.index_of(s) < m",
            "b.index_of(b.last) == 2",
            "[n, m, 2].index_of(many) > 0",
            "[b[1], n].index_of(b[0]) == -1",
        ],
        400,
    );
}

#[test]
fn a_choice_between_two_things_is_what_the_data_says() {
    decided(
        &[
            "(n < 2 ? u : [m, s])[0] > 1",
            "(n < 2 ? a : a)[m % 2] > f",
            "(n < 2 ? a : [f, 1]).max > 1",
            "(n < 2 ? b : [n, m])[m % 2] == 2",
            "(n < 2 ? b : [n, m]).index_of(1) == 1",
            "(n < 2 ? [n, m] : [m]) < [1, 2]",
            "(many == 1 ? u : [0]).size + (m == 1 ? [s] : [s, n]).last > 2",
        ],
        400,
    );
}

/// A description with a choice between types that each say which they
/// are, and that says itself which of the cases comes first that is what
/// the choice is made on.
fn choosing(on: &str, cases: &[&str]) -> String {
    let quoted = |text: &str| text.replace('\'', "''");
    let types: String = (0..=cases.len())
        .map(|place| format!("  k{place}: {{instances: {{k: {{value: {place}}}}}}}\n"))
        .collect();
    let written: String = (cases.iter().enumerate())
        .map(|(place, case)| format!("'{}': k{}, ", quoted(case), place + 1))
        .collect();
    let first = (cases.iter().enumerate())
        .rev()
        .fold("0".to_string(), |after, (place, case)| {
            format!("(({on}) == ({case}) ? {} : {after})", place + 1)
        });
    format!(
        "{FIELDS}  - {{id: z, type: {{switch-on: '{}', cases: {{_: k0, {written}}}}}}}
types:
{types}instances:
  is: {{value: '{}'}}
",
        quoted(on),
        quoted(&first),
    )
}

#[test]
fn a_choice_takes_the_first_case_that_the_data_says_is_the_one() {
    let mut drawn = Drawn(0x0dd0_1234_9876_5432);
    let choices: [(&str, &[&str]); 9] = [
        ("f", &["1.5", "-1", "0", "2.5"]),
        ("f", &["a.first", "n", "0.5"]),
        ("f", &["0.0", "-0.0", "1"]),
        ("n", &["m", "s", "2"]),
        ("n", &["1.0", "m * 1.0", "f"]),
        ("s", &["n - 1", "6 / n", "-1", "m"]),
        ("n < 2", &["m == 1", "f > 0"]),
        ("b[0]", &["b[1]", "b[2]", "u[m]"]),
        ("a.max", &["f", "m", "1.5"]),
    ];
    for (on, cases) in choices {
        let parsers = parsers(&choosing(on, cases));
        let mut seen = vec![0; cases.len() + 1];
        let mut lost = 0;
        for _ in 0..500 {
            let input = drawn.input();
            let Some(data) = agreed(&parsers, &input) else {
                lost += 1;
                continue;
            };
            let taken = (0..seen.len())
                .find(|place| data.contains(&format!(r#""z":{{"k":{place}}}"#)))
                .unwrap_or_else(|| panic!("{data}"));
            assert!(
                data.contains(&format!(r#""is":{taken}"#)),
                "{on} {cases:?} on {input:02x?}: {data}"
            );
            seen[taken] += 1;
        }
        // The two zeros are one case.
        let never = usize::from(cases.contains(&"-0.0"));
        let none = seen.iter().filter(|times| **times == 0).count();
        assert_eq!(none, never, "{on} {cases:?}: {seen:?}, no match {lost}");
    }
}

/// The key that a file gives: the bytes of the drawn fields are at known
/// places.
type Keyed = (&'static str, fn(&[u8]) -> Vec<u8>);

/// Bytes decoded with a key that is made, or that is one of two.
#[test]
fn bytes_are_decoded_with_the_key_that_the_file_gives() {
    let keys: [Keyed; 5] = [
        ("[n, m]", |file| vec![file[0], file[1]]),
        ("[n, 7, b[1], m]", |file| {
            vec![file[0], 7, file[17], file[1]]
        }),
        ("n < 2 ? b : [m, 9]", |file| match file[0] < 2 {
            true => file[16..19].to_vec(),
            false => vec![file[1], 9],
        }),
        ("n == 0 ? [m] : n == 1 ? b : [b[2], 5]", |file| {
            match file[0] {
                0 => vec![file[1]],
                1 => file[16..19].to_vec(),
                _ => vec![file[18], 5],
            }
        }),
        ("n > 0 ? [1, 2, u[0]] : b", |file| match file[0] > 0 {
            true => vec![1, 2, file[20]],
            false => file[16..19].to_vec(),
        }),
    ];
    let mut drawn = Drawn(0x5a5a_0011_2233_4455);
    for (key, of) in keys {
        let parsers = parsers(&format!(
            "{FIELDS}  - {{id: z, size: 5, process: 'xor({key})'}}\n"
        ));
        let mut read = 0;
        for _ in 0..200 {
            let mut input = drawn.input();
            input.truncate(20 + usize::from(input[19]));
            let secret: Vec<u8> = (0..5).map(|_| drawn.below(256) as u8).collect();
            input.extend(&secret);
            let Some(data) = agreed(&parsers, &input) else {
                // The one key that asks for an element that may not be.
                assert!(key.contains("u[0]") && input[0] > 0 && input[19] == 0);
                continue;
            };
            let key = of(&input);
            let decoded = secret.iter().zip(key.iter().cycle());
            let decoded: String = decoded
                .map(|(byte, key)| format!("{:02x}", byte ^ key))
                .collect();
            assert!(
                data.contains(&format!(r#""z":"{decoded}""#)),
                "{key:?} on {input:02x?}: {data}"
            );
            read += 1;
        }
        assert!(read > 100, "{key}: {read}");
    }
}

/// What a file says of a condition: nothing where it reaches what the file
/// does not have.
type Reaches = (&'static str, fn(&[u8]) -> Option<bool>);

/// Conditions that name what the file may not have, which is asked for only
/// where it is reached: what each engine reads is what the bytes say.
#[test]
fn what_is_not_reached_is_not_looked_for() {
    fn part(file: &[u8], at: usize) -> Option<u8> {
        let start = usize::from(file[1]);
        // The three elements are there, or none is.
        file.get(start..start + 6)?.get(at).copied()
    }
    let conds: [Reaches; 7] = [
        ("n == 1 and parts[1].a > 99", |file| match file[0] {
            1 => Some(part(file, 2)? > 99),
            _ => Some(false),
        }),
        ("n > 0 or parts.last.b > 99", |file| match file[0] {
            0 => Some(part(file, 5)? > 99),
            _ => Some(true),
        }),
        ("n == 0 ? parts.size == 3 : n == 2", |file| match file[0] {
            0 => Some(part(file, 0).is_some()).filter(|there| *there),
            n => Some(n == 2),
        }),
        ("n > 0 and (n > 1 or parts[0].a > 99)", |file| {
            match file[0] {
                1 => Some(part(file, 0)? > 99),
                n => Some(n > 1),
            }
        }),
        ("n == 1 and here == 3", |file| {
            Some(file[0] == 1 && file[1] / 2 == 3)
        }),
        ("n < 2 and 90 / m > 9", |file| match (file[0], file[1]) {
            (0 | 1, 0) => None,
            (0 | 1, m) => Some(90 / m > 9),
            _ => Some(false),
        }),
        ("n == 1 and half > 50", |file| match file[0] {
            1 => Some(part(file, 0)? / 2 > 50),
            _ => Some(false),
        }),
    ];
    let mut drawn = Drawn(0x0f0f_1234_8765_4321);
    for (cond, says) in conds {
        let parsers = parsers(&format!(
            "meta: {{id: t, endian: le}}
seq:
  - {{id: n, type: u1}}
  - {{id: m, type: u1}}
  - {{id: 'yes', type: u1, if: '{cond}'}}
  - {{id: rest, size: 4}}
instances:
  parts: {{pos: m, type: pair, repeat: expr, repeat-expr: 3}}
  half: {{value: parts.first.a / 2}}
  here: {{value: m / _io.pos}}
types:
  pair: {{seq: [{{id: a, type: u1}}, {{id: b, type: u1}}]}}
"
        ));
        let (mut held, mut fell, mut none) = (0, 0, 0);
        for _ in 0..400 {
            let mut input = vec![drawn.below(3) as u8, drawn.below(12) as u8];
            input.extend((0..10).map(|_| drawn.below(256) as u8));
            let data = agreed(&parsers, &input);
            match (says(&input), data) {
                (None, None) => none += 1,
                (Some(yes), Some(data)) => {
                    assert_eq!(data.contains("yes"), yes, "{cond} on {input:02x?}: {data}");
                    *(if yes { &mut held } else { &mut fell }) += 1;
                }
                (said, data) => panic!("{cond} on {input:02x?}: {said:?} and {data:?}"),
            }
        }
        assert!(held > 5 && fell > 5, "{cond}: {held} {fell} {none}");
        assert_eq!(none > 5, !cond.contains("here"), "{cond}: {none}");
    }
}

/// The data says where the stream stands after a number of a choice: right
/// after it, whatever its field says of its bytes.
#[test]
fn the_data_says_where_a_number_of_a_choice_ends() {
    for said in ["size: 3", "terminator: 7", "size: 1, process: xor(1)"] {
        let source = format!(
            "meta: {{id: t, endian: le, bit-endian: le}}
seq:
  - {{id: n, type: u1}}
  - {{id: z, {said}, type: {{switch-on: n, cases: {{1: u1, 2: b8, 3: u2, 4: one}}}}}}
  - {{id: there, size: 0, if: at > 0}}
types:
  one: {{seq: [{{id: a, type: u1}}]}}
instances:
  at: {{value: _io.pos}}
"
        );
        let parsers = parsers(&source);
        let at = |n: u8| {
            let data = agreed(&parsers, &[n, 6, 7, 7, 7]).unwrap();
            data[data.find(r#""at":"#).unwrap() + 5..].to_string()
        };
        assert_eq!(at(1), "2}", "{said}");
        assert_eq!(at(2), "2}", "{said}");
        assert_eq!(at(3), "3}", "{said}");
        let one = if said == "size: 3" { "4}" } else { "3}" };
        let one = if said.contains("process") { "2}" } else { one };
        assert_eq!(at(4), one, "{said}");
    }
}
