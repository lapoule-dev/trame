//! Strings and bytes that a description makes, read by every engine: each
//! gives the data that the reference engine gives, and what an expression
//! is there is what the expression language says it is ([`eval`]), which
//! knows nothing of plans.

use trame_cli::{Engine, Parser};
use trame_core::encoding::Encoding;
use trame_core::expr::{Env, EvalError, Value, eval, parse};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    };
    Engine::ALL.map(|engine| {
        Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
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

/// What the fields of [`HEAD`] hold.
struct File {
    s: &'static str,
    n: i8,
    d: &'static str,
    b: &'static [u8],
}

/// The fields that the expressions name: a string, a number of one byte, a
/// string in another encoding, and bytes.
const HEAD: &str = "
meta:
  id: t
  endian: le
  encoding: UTF-8
seq:
  - id: s
    type: strz
  - id: n
    type: s1
  - id: d
    type: strz
    encoding: ASCII
  - id: b
    size: 3
";

const FILES: [File; 6] = [
    File {
        s: "AbcA",
        n: 2,
        d: "1234",
        b: b"xyz",
    },
    File {
        s: "aéω😀",
        n: 3,
        d: "12",
        b: b"\x31\x32\x33",
    },
    File {
        s: "",
        n: 0,
        d: "",
        b: b"\0\0\0",
    },
    File {
        s: "12",
        n: -5,
        d: "0ab",
        b: b"a\xff\x00",
    },
    File {
        s: "3",
        n: 1,
        d: "3",
        b: b"333",
    },
    File {
        s: "zz",
        n: 127,
        d: "7",
        b: b"\x80\x41\x42",
    },
];

impl File {
    fn bytes(&self) -> Vec<u8> {
        let (s, d) = (self.s.as_bytes(), self.d.as_bytes());
        [s, &[0, self.n as u8], d, &[0], self.b].concat()
    }
}

impl Env for File {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Ok(match name {
            "s" => Value::Str(self.s.into()),
            "n" => Value::Int(self.n.into()),
            "d" => Value::Str(self.d.into()),
            "b" => Value::Bytes(self.b.into()),
            _ => return Err(EvalError::UnknownName(name.into())),
        })
    }

    fn lists_are_bytes(&self) -> bool {
        true
    }
}

/// Reads each file with a field for each of these conditions, read only
/// where it holds, and holds every engine to what the conditions are for
/// the expression language: an error in one of them is no match. How many
/// were false, true, and no match.
fn hold_as_they_say(conds: &[String]) -> [usize; 3] {
    let field = |(at, cond): (usize, &String)| {
        let quoted = cond.replace('\'', "''");
        format!("  - id: same{at}\n    size: 0\n    if: '{quoted}'\n")
    };
    let fields: String = conds.iter().enumerate().map(field).collect();
    let parsers = parsers(&format!("{HEAD}{fields}"));
    let written: Vec<_> = conds.iter().map(|cond| parse(cond).unwrap()).collect();
    let mut answers = [0; 3];
    for file in &FILES {
        let each = written.iter().map(|cond| match eval(cond, file) {
            Ok(Value::Bool(holds)) => Some(holds),
            Ok(other) => panic!("{cond} is {other:?}"),
            Err(_) => None,
        });
        let expected: Option<Vec<bool>> = each.collect();
        let data = agreed(&parsers, &file.bytes());
        let has = |data: &String, at| data.contains(&format!("\"same{at}\""));
        let found = data.map(|data| (0..conds.len()).map(|at| has(&data, at)).collect());
        assert_eq!(found, expected, "{conds:?} of {:?}", file.s);
        match found {
            Some(found) => found
                .iter()
                .for_each(|held| answers[usize::from(*held)] += 1),
            None => answers[2] += 1,
        }
    }
    answers
}

/// Each answer came more often than that: nothing here is empty.
fn all_came(answers: Vec<[usize; 3]>, often: usize) {
    let all = (0..3).map(|at| answers.iter().map(|one| one[at]).sum::<usize>());
    let all: Vec<usize> = all.collect();
    assert!(all.iter().all(|count| *count > often), "{all:?}");
}

/// Strings that are read.
const READ: &[&str] = &["s", "d"];

/// Strings that are made, in each way there is.
const TEXTS: &[&str] = &[
    "(s + d)",
    "(d + s + d)",
    r#"("<" + s + ">")"#,
    "n.to_s",
    "(n * 1000 - 7).to_s",
    r#"f"{s}{n}/{d}""#,
    "s.reverse",
    "(s + d).reverse",
    "s.substring(0, 1)",
    "s.substring(0, n)",
    "(s + d).substring(n, n + 1)",
    r#"b.to_s("ASCII")"#,
    r#"b.to_s("ISO-8859-1")"#,
    r#"[n + 48, 49].to_s("ASCII")"#,
    r#"s.to_b("UTF-16LE").to_s("UTF-16LE")"#,
];

/// Bytes that are made.
const RUNS: &[&str] = &[
    r#"s.to_b("UTF-8")"#,
    r#"s.to_b("UTF-16BE")"#,
    r#"(s + d).to_b("ASCII")"#,
    r#"n.to_s.to_b("UTF-32LE")"#,
];

#[test]
fn what_is_made_is_measured_as_it_is_worked_out() {
    let mut answers = Vec::new();
    let mut tried = |value: &str, uses: &[&str]| {
        for used in uses {
            let conds = ["== 3", "> n"].map(|with| format!("{value}{used} {with}"));
            answers.push(hold_as_they_say(&conds));
        }
    };
    for text in TEXTS {
        tried(text, &[".length", ".to_i", ".to_i(16)"]);
    }
    for run in RUNS {
        tried(
            run,
            &[
                ".length", ".size", ".first", ".last", ".min", ".max", "[1]", "[n]",
            ],
        );
    }
    all_came(answers, 25);
}

/// Every way to compare two values.
fn compared(one: &str, other: &str) -> Vec<String> {
    let ways = ["==", "!=", "<", "<=", ">", ">="];
    ways.map(|way| format!("{one} {way} {other}")).to_vec()
}

#[test]
fn strings_that_are_made_are_compared_as_they_are_written() {
    let mut answers = Vec::new();
    let with = ["s", "d", "(s + n.to_s)", "s.reverse", r#""12""#, r#""aé""#];
    for text in READ.iter().chain(TEXTS) {
        // ASCII does not write that constant.
        let ascii = ["d", r#"b.to_s("ASCII")"#].contains(text);
        let written = |other: &&str| !(ascii && other.contains('é'));
        for other in with.into_iter().filter(written) {
            answers.push(hold_as_they_say(&compared(text, other)));
            answers.push(hold_as_they_say(&compared(other, text)));
        }
    }
    all_came(answers, 100);
}

#[test]
fn bytes_that_are_made_are_compared_as_they_are_written() {
    let mut answers = Vec::new();
    let with = ["b", r#"s.to_b("UTF-8")"#, "[0x31, 0x32]", "[0x33, 0, 0, 0]"];
    for run in ["b"].iter().chain(RUNS) {
        for other in with {
            answers.push(hold_as_they_say(&compared(run, other)));
            answers.push(hold_as_they_say(&compared(other, run)));
        }
    }
    all_came(answers, 7);
}

/// Encodings of every form: of one byte, of several, that write a
/// character in two ways, or that say no order.
const ENCODINGS: [&str; 9] = [
    "UTF-8",
    "ISO-8859-1",
    "windows-1252",
    "IBM437",
    "UTF-16LE",
    "UTF-16",
    "UTF-32LE",
    "Shift_JIS",
    "Big5",
];

#[test]
fn strings_in_two_encodings_are_compared_as_text() {
    // The last two are in the order of their characters and not in that of
    // their code units.
    let texts = ["", "a", "ab", "\u{e9}", "\u{2252}", "\u{ff5e}", "\u{1f600}"];
    let mut answers = Vec::new();
    for one in ENCODINGS {
        for other in ENCODINGS {
            let field = |id: &str, encoding: &str| {
                format!(
                    "  - id: len_{id}\n    type: u1\n  - id: {id}\n    type: str\n    \
                     size: len_{id}\n    encoding: {encoding}\n"
                )
            };
            let conds = ["a == b", "a < b", "a >= b", "a + b == b + a"];
            let same = |(at, cond): (usize, &&str)| {
                format!("  - id: same{at}\n    size: 0\n    if: {cond}\n")
            };
            let same: String = conds.iter().enumerate().map(same).collect();
            let fields = [field("a", one), field("b", other), same].concat();
            let parsers = parsers(&format!("meta:\n  id: t\nseq:\n{fields}"));
            let writings = |encoding: &str, text| {
                let encoding = Encoding::named(encoding).unwrap();
                encoding.writings(text, 64).unwrap()
            };
            let mut answer = [0; 3];
            for a in texts {
                for b in texts {
                    for first in writings(one, a) {
                        for second in writings(other, b) {
                            let len = |bytes: &[u8]| [bytes.len() as u8];
                            let input = [&len(&first)[..], &first, &len(&second), &second].concat();
                            let data = agreed(&parsers, &input).unwrap();
                            let expected =
                                [a == b, a < b, a >= b, [a, b].concat() == [b, a].concat()];
                            let found =
                                [0, 1, 2, 3].map(|at| data.contains(&format!("\"same{at}\"")));
                            assert_eq!(found, expected, "{a:?} in {one}, {b:?} in {other}");
                            expected
                                .iter()
                                .for_each(|held| answer[usize::from(*held)] += 1);
                        }
                    }
                }
            }
            // Bytes that are no text are no match, where they are written
            // again.
            if one != other && one == "UTF-16LE" {
                assert_eq!(agreed(&parsers, b"\x01a\x00"), None, "{other}");
                answer[2] += 1;
            }
            answers.push(answer);
        }
    }
    all_came(answers, 5);
}
