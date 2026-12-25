//! Floats, lists of numbers, choices and computed cases, read by every
//! engine: compiled code gives the data that the reference engine gives,
//! and what a plan decides with an expression is what the data says the
//! expression is, on files of every kind.

use std::cell::Cell;

use trame_testing::agreement::json;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::parsers;
use trame_testing::tag;

/// A float of four bytes: a small one for the most part, and now and then an
/// edge or what is no number.
fn single(choices: &mut Choices) -> f32 {
    const EDGES: [f32; 6] = [0.0, -0.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 1e30];
    match choices.one_in(8) {
        true => choices.pick(&EDGES),
        false => (choices.below(12) as f32 - 4.0) / 2.0,
    }
}

/// The bytes that [`FIELDS`] reads: small numbers that meet often.
fn file(choices: &mut Choices) -> Vec<u8> {
    let mut file = vec![choices.below(4) as u8, choices.below(4) as u8];
    file.extend((choices.below(9) as i16 - 4).to_le_bytes());
    for _ in 0..3 {
        file.extend(single(choices).to_le_bytes());
    }
    file.extend([5, 5, 5, 3].map(|most| choices.below(most) as u8));
    file.extend([(); 6].map(|()| choices.below(4) as u8));
    file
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

/// Holds what each condition decides in a plan to what the data says it is.
/// Each is true on some files and false on others: one that is always the
/// same tries nothing.
fn decided(conds: &[&str]) {
    for cond in conds {
        let parsers = parsers(&deciding(cond));
        let seen = [Cell::new(0), Cell::new(0)];
        drawn(150, 30, |choices| {
            let input = file(choices);
            let Some(data) = json(&parsers, &input) else {
                return;
            };
            let there = data.contains(r#""there":"""#);
            let said = format!(r#""is":{there}"#);
            assert!(data.contains(&said), "{cond} on {input:02x?}: {data}");
            let seen = &seen[usize::from(there)];
            seen.set(seen.get() + 1);
        });
        assert!(seen.iter().all(|seen| seen.get() > 0), "{cond}: {seen:?}");
    }
}

#[tag(drawn)]
#[test]
fn floats_of_arrays_and_of_lists_are_what_the_data_says() {
    decided(&[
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
    ]);
}

#[tag(drawn)]
#[test]
fn lists_are_compared_as_the_data_says() {
    decided(&[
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
    ]);
}

#[tag(drawn)]
#[test]
fn a_byte_is_where_the_data_says() {
    decided(&[
        "b.index_of(2) == 1",
        "b.index_of(n) >= 0",
        "b.index_of(s) < m",
        "b.index_of(b.last) == 2",
        "[n, m, 2].index_of(many) > 0",
        "[b[1], n].index_of(b[0]) == -1",
    ]);
}

#[tag(drawn)]
#[test]
fn a_choice_between_two_things_is_what_the_data_says() {
    decided(&[
        "(n < 2 ? u : [m, s])[0] > 1",
        "(n < 2 ? a : a)[m % 2] > f",
        "(n < 2 ? a : [f, 1]).max > 1",
        "(n < 2 ? b : [n, m])[m % 2] == 2",
        "(n < 2 ? b : [n, m]).index_of(1) == 1",
        "(n < 2 ? [n, m] : [m]) < [1, 2]",
        "(many == 1 ? u : [0]).size + (m == 1 ? [s] : [s, n]).last > 2",
    ]);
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

#[tag(drawn)]
#[test]
fn a_choice_takes_the_first_case_that_the_data_says_is_the_one() {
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
        let seen = vec![Cell::new(0); cases.len() + 1];
        drawn(200, 30, |choices| {
            let input = file(choices);
            let Some(data) = json(&parsers, &input) else {
                return;
            };
            let taken = (0..seen.len())
                .find(|place| data.contains(&format!(r#""z":{{"k":{place}}}"#)))
                .unwrap_or_else(|| panic!("{data}"));
            let said = format!(r#""is":{taken}"#);
            assert!(
                data.contains(&said),
                "{on} {cases:?} on {input:02x?}: {data}"
            );
            seen[taken].set(seen[taken].get() + 1);
        });
        // The two zeros are one case.
        let never = usize::from(cases.contains(&"-0.0"));
        let none = seen.iter().filter(|times| times.get() == 0).count();
        assert_eq!(none, never, "{on} {cases:?}: {seen:?}");
    }
}

/// The key that a file gives: the bytes of the drawn fields are at known
/// places.
type Keyed = (&'static str, fn(&[u8]) -> Vec<u8>);

/// Bytes decoded with a key that is made, or that is one of two.
#[tag(drawn)]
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
    for (key, of) in keys {
        let parsers = parsers(&format!(
            "{FIELDS}  - {{id: z, size: 5, process: 'xor({key})'}}\n"
        ));
        let read = Cell::new(0);
        drawn(100, 60, |choices| {
            let mut input = file(choices);
            input.truncate(20 + usize::from(input[19]));
            let secret = [(); 5].map(|()| choices.byte());
            input.extend(secret);
            let Some(data) = json(&parsers, &input) else {
                // The one key that asks for an element that may not be.
                assert!(key.contains("u[0]") && input[0] > 0 && input[19] == 0);
                return;
            };
            let key = of(&input);
            let decoded = secret.iter().zip(key.iter().cycle());
            let decoded: String = decoded
                .map(|(byte, key)| format!("{:02x}", byte ^ key))
                .collect();
            let said = format!(r#""z":"{decoded}""#);
            assert!(data.contains(&said), "{key:?} on {input:02x?}: {data}");
            read.set(read.get() + 1);
        });
        assert!(read.get() > 50, "{key}: {read:?}");
    }
}

/// What a file says of a condition: nothing where it reaches what the file
/// does not have.
type Reaches = (&'static str, fn(&[u8]) -> Option<bool>);

/// Conditions that name what the file may not have, which is asked for only
/// where it is reached: what each engine reads is what the bytes say.
#[tag(drawn)]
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
        let [held, fell, none] = [(); 3].map(|()| Cell::new(0));
        drawn(150, 40, |choices| {
            let mut input = vec![choices.below(3) as u8, choices.below(12) as u8];
            input.extend([(); 10].map(|()| choices.below(256) as u8));
            let data = json(&parsers, &input);
            let seen = match (says(&input), data) {
                (None, None) => &none,
                (Some(yes), Some(data)) => {
                    assert_eq!(data.contains("yes"), yes, "{cond} on {input:02x?}: {data}");
                    if yes { &held } else { &fell }
                }
                (said, data) => panic!("{cond} on {input:02x?}: {said:?} and {data:?}"),
            };
            seen.set(seen.get() + 1);
        });
        let [held, fell, none] = [held, fell, none].map(Cell::into_inner);
        assert!(held > 2 && fell > 2, "{cond}: {held} {fell} {none}");
        assert_eq!(none > 2, !cond.contains("here"), "{cond}: {none}");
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
            let data = json(&parsers, &[n, 6, 7, 7, 7]).unwrap();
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
