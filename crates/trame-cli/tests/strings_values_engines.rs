//! Strings and bytes that a description makes, read by every engine: each
//! gives the data that the reference engine gives, and what an expression
//! is there is what the expression language says it is ([`eval`]), which
//! knows nothing of plans.

use trame_cli::{Engine, Parser};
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

/// Reads each file with a field that is read only where a condition holds,
/// and holds every engine to what the condition is for the expression
/// language: an error there is no match.
fn holds_as_it_says(cond: &str) -> [Option<bool>; FILES.len()] {
    let quoted = cond.replace('\'', "''");
    let parsers = parsers(&format!(
        "{HEAD}  - id: same\n    size: 0\n    if: '{quoted}'\n"
    ));
    let written = parse(cond).unwrap();
    FILES.each_ref().map(|file| {
        let expected = match eval(&written, file) {
            Ok(Value::Bool(holds)) => Some(holds),
            Ok(other) => panic!("{cond} is {other:?}"),
            Err(_) => None,
        };
        let data = agreed(&parsers, &file.bytes());
        let found = data.map(|data| data.contains("\"same\""));
        assert_eq!(found, expected, "{cond} of {:?}", file.s);
        found
    })
}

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
    let mut answers = [0; 3];
    let mut tried = |value: &str, uses: &[&str]| {
        for used in uses {
            for with in ["== 3", "> n"] {
                for held in holds_as_it_says(&format!("{value}{used} {with}")) {
                    answers[held.map_or(2, usize::from)] += 1;
                }
            }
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
    // Each of the three answers came often: nothing here is empty.
    assert!(answers.iter().all(|count| *count > 50), "{answers:?}");
}
