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

/// What the expressions of a type name: the fields of [`HEAD`], and what
/// the type is handed. `_parent` has the fields as well.
struct Names<'a> {
    file: &'a File,
    handed: Vec<(&'a str, Result<Value, EvalError>)>,
}

impl Env for Names<'_> {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        if let Some((_, value)) = self.handed.iter().find(|(param, _)| *param == name) {
            return value.clone();
        }
        Ok(match name {
            "s" => Value::Str(self.file.s.into()),
            "n" => Value::Int(self.file.n.into()),
            "d" => Value::Str(self.file.d.into()),
            "b" => Value::Bytes(self.file.b.into()),
            "_parent" => Value::Obj(0),
            _ => return Err(EvalError::UnknownName(name.into())),
        })
    }

    fn member(&self, _: u64, name: &str) -> Result<Value, EvalError> {
        self.name(name)
    }

    fn lists_are_bytes(&self) -> bool {
        true
    }
}

/// The fields of a type, one for each of these conditions, each read only
/// where its condition holds.
fn fields(conds: &[String], indent: &str) -> String {
    let field = |(at, cond): (usize, &String)| {
        let quoted = cond.replace('\'', "''");
        format!("{indent}- id: same{at}\n{indent}  size: 0\n{indent}  if: '{quoted}'\n")
    };
    conds.iter().enumerate().map(field).collect()
}

/// Reads each file with a description whose fields say which of these
/// conditions hold ([`fields`]), and holds every engine to what the
/// conditions are for the expression language: an error in one of them is
/// no match. `handed` are the parameters that they name, and what each is
/// where [`HEAD`] is read. How many were false, true, and no match.
fn holds(source: &str, handed: &[(&str, &str)], conds: &[String]) -> [usize; 3] {
    let parsers = parsers(source);
    let written: Vec<_> = conds.iter().map(|cond| parse(cond).unwrap()).collect();
    let mut answers = [0; 3];
    for file in &FILES {
        let around = Names {
            file,
            handed: Vec::new(),
        };
        let given = |(param, arg): &(_, &str)| (*param, eval(&parse(arg).unwrap(), &around));
        let names = Names {
            file,
            handed: handed.iter().map(given).collect(),
        };
        let each = written.iter().map(|cond| match eval(cond, &names) {
            Ok(Value::Bool(holds)) => Some(holds),
            Ok(other) => panic!("{cond} is {other:?}"),
            Err(_) => None,
        });
        let expected: Option<Vec<bool>> = each.collect();
        let data = agreed(&parsers, &file.bytes());
        let has = |data: &String, at| data.contains(&format!("\"same{at}\""));
        let found = data.map(|data| (0..conds.len()).map(|at| has(&data, at)).collect());
        assert_eq!(found, expected, "{conds:?} of {:?}\n{source}", file.s);
        match found {
            Some(found) => found
                .iter()
                .for_each(|held| answers[usize::from(*held)] += 1),
            None => answers[2] += 1,
        }
    }
    answers
}

/// The same of conditions in the first type itself.
fn hold_as_they_say(conds: &[String]) -> [usize; 3] {
    let source = format!("{HEAD}{}", fields(conds, "  "));
    holds(&source, &[], conds)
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

/// The same of conditions on `p` in a type that is handed this for it, the
/// parameter being declared so.
fn hold_of_a_parameter(declared: &str, arg: &str, conds: &[String]) -> [usize; 3] {
    let quoted = arg.replace('\'', "''");
    let source = format!(
        "{HEAD}  - id: taker\n    type: 'taker({quoted})'\ntypes:\n  taker:\n    params:\n      \
         - id: p\n{declared}    seq:\n{}",
        fields(conds, "      ")
    );
    holds(&source, &[("p", arg)], conds)
}

/// Strings of every sort: read, made, written, and one of two.
const STRINGS: &[&str] = &[
    "s",
    "d",
    r#""12""#,
    "(s + d)",
    "s.reverse",
    "n.to_s",
    "s.substring(0, n)",
    r#"b.to_s("ISO-8859-1")"#,
    "(n == 2 ? s : d)",
    "(n < 2 ? n.to_s : d.reverse)",
];

/// Bytes of every sort.
const BYTES: &[&str] = &[
    "b",
    "[0x31, 0x32, 0x33]",
    r#"s.to_b("UTF-8")"#,
    r#"(n == 2 ? b : d.to_b("ASCII"))"#,
];

#[test]
fn a_string_is_handed_to_a_type() {
    let mut answers = Vec::new();
    for arg in STRINGS {
        for conds in [
            &["p.length > 2", "p.length == 2"][..],
            &["p.to_i > 9"],
            &["p.to_i(16) < 0x100"],
            &[
                r#"p == "12""#,
                r#"p != "3""#,
                r#""AbcA" == p"#,
                r#"p < "3""#,
            ],
            &["p == _parent.s", "p != _parent.d", "p <= _parent.s"],
            &[r#"p.reverse == "21""#, "p.reverse == p"],
            &[r#"p.substring(0, 1) == "1""#],
            &["p.substring(0, _parent.n) == p", "p.substring(1, 2) < p"],
            &[r#"(p + "x").length == 3"#, r#"p + "x" == "12x""#],
            &[r#"f"{p}-{p}" == "3-3""#, "_parent.s + p == p + _parent.s"],
        ] {
            let conds: Vec<String> = conds.iter().map(|cond| cond.to_string()).collect();
            answers.push(hold_of_a_parameter("        type: str\n", arg, &conds));
        }
    }
    all_came(answers, 50);
}

#[test]
fn bytes_are_handed_to_a_type() {
    let mut answers = Vec::new();
    for arg in BYTES {
        for (declared, conds) in [
            (
                "        type: bytes\n",
                &["p.length > 2", "p.size == 2"][..],
            ),
            ("", &["p.first == 0x31", "p.last == 0x33"]),
            ("        type: bytes\n", &["p.min < 0x31", "p.max > 0x33"]),
            (
                "        type: bytes\n",
                &["p[0] == 0x31", "p[_parent.n] > 0x31"],
            ),
            (
                "        type: bytes\n",
                &[
                    "p == [0x31, 0x32, 0x33]",
                    "p != [0x31]",
                    "p >= [0x31, 0x32]",
                ],
            ),
            ("", &["p == _parent.b", "p != _parent.b", "p < _parent.b"]),
            (
                "        type: bytes\n",
                &[r#"p.to_s("ISO-8859-1") == "123""#],
            ),
            ("", &[r#"p.to_s("ASCII").to_i > 9"#]),
        ] {
            let conds: Vec<String> = conds.iter().map(|cond| cond.to_string()).collect();
            answers.push(hold_of_a_parameter(declared, arg, &conds));
        }
    }
    all_came(answers, 10);
}

/// What the last field of a file may be held to: `_` is the field, `s`,
/// `n`, `d` and `b` those of [`HEAD`]. Reads each file with each of these
/// bytes after it, the field `x` having these keys and this `valid`, and
/// holds every engine to what `cond` is for the expression language.
fn held_to(keys: &str, valid: &str, cond: &str, last: &[(&[u8], Value)]) -> [usize; 3] {
    let lines: String = valid.lines().map(|line| format!("    {line}\n")).collect();
    let parsers = parsers(&format!("{HEAD}  - id: x\n{keys}{lines}"));
    let cond = parse(cond).unwrap();
    let mut answers = [0; 3];
    for file in &FILES {
        for (bytes, value) in last {
            let names = Names {
                file,
                handed: vec![("_", Ok(value.clone()))],
            };
            // What cannot be worked out is no match, as what does not hold.
            let expected = eval(&cond, &names).map(|value| value == Value::Bool(true));
            let input = [file.bytes(), bytes.to_vec()].concat();
            let found = agreed(&parsers, &input).is_some();
            let about = format!("{valid}\nof {:?} and {value:?}", file.s);
            assert_eq!(found, expected == Ok(true), "{about}");
            answers[expected.map_or(2, usize::from)] += 1;
        }
    }
    answers
}

/// The ways `valid` compares a field with other values, and what each says.
fn ways(one: &str, other: &str) -> Vec<(String, String)> {
    let quoted = |value: &str| format!("'{}'", value.replace('\'', "''"));
    let [first, second] = [quoted(one), quoted(other)];
    vec![
        (format!("valid: {first}"), format!("_ == {one}")),
        (
            format!("valid:\n  min: {first}\n  max: {second}"),
            format!("_ >= {one} and _ <= {other}"),
        ),
        (
            format!("valid:\n  any-of: [{first}, {second}, {first}]"),
            format!("_ == {one} or _ == {other}"),
        ),
        (
            format!("valid:\n  expr: {}", quoted(&format!("_ != {one}"))),
            format!("_ != {one}"),
        ),
    ]
}

#[test]
fn a_string_is_held_to_what_a_description_makes() {
    let long = format!("\"{}\"", "z".repeat(65));
    let mut answers = Vec::new();
    for encoding in ["UTF-8", "IBM437", "UTF-16LE"] {
        let writes = Encoding::named(encoding).unwrap();
        let texts = ["", "2", "12", "AbcA", "a\u{e9}", "\u{e9}", "zz", "zzz"];
        let last = texts.map(|text| {
            let bytes = writes.writings(text, 1).unwrap().remove(0);
            (bytes, Value::Str(text.into()))
        });
        let last: Vec<(&[u8], Value)> = last
            .iter()
            .map(|(bytes, value)| (&bytes[..], value.clone()))
            .collect();
        let keys = format!("    type: str\n    size-eos: true\n    encoding: {encoding}\n");
        for (one, other) in [
            ("s", "d"),
            ("d", r#""zz""#),
            ("n.to_s", "(s + d)"),
            ("s.substring(0, n)", r#""\u00e9""#),
            (r#""\u00e9""#, &long),
            (r#""a""#, r#"b.to_s("ASCII")"#),
        ] {
            for (valid, cond) in ways(one, other) {
                answers.push(held_to(&keys, &valid, &cond, &last));
            }
        }
    }
    all_came(answers, 30);
}

#[test]
fn bytes_are_held_to_what_a_description_makes() {
    let long = format!("[{}]", vec!["0x33"; 65].join(", "));
    let runs: [&[u8]; 8] = [
        b"",
        b"2",
        b"12",
        b"xyz",
        b"333",
        b"3333",
        b"zz",
        b"\x80\x41\x42",
    ];
    let mut answers = Vec::new();
    // Bytes as they stand, and bytes that are decoded first.
    for (keys, key) in [
        ("    size-eos: true\n", 0),
        ("    size-eos: true\n    process: xor(0x5a)\n", 0x5a),
    ] {
        let stand = runs.map(|run| run.iter().map(|byte| byte ^ key).collect::<Vec<_>>());
        let last: Vec<(&[u8], Value)> = stand
            .iter()
            .zip(runs)
            .map(|(bytes, run)| (&bytes[..], Value::Bytes(run.into())))
            .collect();
        for (one, other) in [
            ("b", "[0x7a, 0x7a]"),
            (r#"n.to_s.to_b("ASCII")"#, "b"),
            ("[0x31, 0x32]", "[0x33, 0x33, 0x33]"),
            ("[0x33]", &long),
            // No match where it is not ASCII.
            (r#"s.to_b("ASCII")"#, "b"),
            (r#"d.to_b("UTF-8")"#, r#"(s + d).to_b("UTF-8")"#),
        ] {
            for (valid, cond) in ways(one, other) {
                answers.push(held_to(keys, &valid, &cond, &last));
            }
        }
    }
    all_came(answers, 10);
}

#[test]
fn bytes_that_are_decoded_are_compared_with_a_constant() {
    let conds = [
        "x == [0x31, 0x32]",
        "x != [0x33]",
        "[0x33, 0x33, 0x33] == x",
        "x < [0x33]",
        "x >= b",
        "x.length == 3 and x == [0x33, 0x33, 0x33]",
    ];
    let conds = conds.map(String::from);
    let mut answers = [0; 2];
    for size in ["size: 3", "size: 4\n    pad-right: 0", "terminator: 0"] {
        let source = format!(
            "{HEAD}  - id: x\n    {size}\n    process: xor(0x20)\n{}",
            fields(&conds, "  ")
        );
        let parsers = parsers(&source);
        for file in &FILES {
            for run in [b"12", &b"333"[..], b"3", b"xyz", b"4"] {
                let mut stands: Vec<u8> = run.iter().map(|byte| byte ^ 0x20).collect();
                match size {
                    "size: 3" if run.len() != 3 => continue,
                    "size: 3" => {}
                    "terminator: 0" => stands.push(0),
                    _ => stands.resize(4, 0),
                }
                let names = Names {
                    file,
                    handed: vec![("x", Ok(Value::Bytes(run.into())))],
                };
                let data = agreed(&parsers, &[file.bytes(), stands].concat()).unwrap();
                for (at, cond) in conds.iter().enumerate() {
                    let expected = eval(&parse(cond).unwrap(), &names);
                    let found = data.contains(&format!("\"same{at}\""));
                    assert_eq!(expected, Ok(Value::Bool(found)), "{cond} of {run:?}");
                    answers[usize::from(found)] += 1;
                }
            }
        }
    }
    assert!(answers.iter().all(|count| *count > 100), "{answers:?}");
}

#[test]
fn a_key_is_made_or_handed_or_in_another_structure() {
    let text = b"warp and weft";
    let digits =
        |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };
    let mut answers = [0; 2];
    for (key, handed) in [
        ("b", false),
        (r#"s.to_b("UTF-8")"#, false),
        (r#"(s + d).to_b("UTF-8")"#, false),
        (r#"(n == 2 ? b : n.to_s.to_b("ASCII"))"#, false),
        ("b", true),
        ("[0x10, 0x20, 0x30]", true),
        (r#"d.to_b("UTF-16LE")"#, true),
    ] {
        let quoted = key.replace('\'', "''");
        let x = |indent: &str, key: &str| {
            let keys = [
                "size-eos: true".to_string(),
                format!("process: 'xor({key})'"),
            ];
            let keys: String = keys
                .iter()
                .map(|key| format!("{indent}  {key}\n"))
                .collect();
            format!("{indent}- id: x\n{keys}")
        };
        let source = match handed {
            true => format!(
                "{HEAD}  - id: taker\n    type: 'taker({quoted})'\ntypes:\n  taker:\n    \
                 params:\n      - id: p\n        type: bytes\n    seq:\n{}",
                x("      ", "p")
            ),
            false => format!("{HEAD}{}", x("  ", &quoted)),
        };
        let parsers = parsers(&source);
        for file in &FILES {
            let names = Names {
                file,
                handed: Vec::new(),
            };
            let key = match eval(&parse(key).unwrap(), &names) {
                Ok(Value::Bytes(key)) => key,
                other => panic!("{key}: {other:?}"),
            };
            let keys = key.iter().cycle();
            let stands: Vec<u8> = text
                .iter()
                .zip(keys)
                .map(|(byte, key)| byte ^ key)
                .collect();
            // A key of no byte decodes nothing.
            let expected = (!key.is_empty()).then(|| digits(text));
            let input = match key.is_empty() {
                true => [file.bytes(), text.to_vec()].concat(),
                false => [file.bytes(), stands].concat(),
            };
            let found = agreed(&parsers, &input);
            let same = match (&found, &expected) {
                (Some(data), Some(expected)) => data.contains(&format!(r#""x":"{expected}""#)),
                (None, None) => true,
                _ => false,
            };
            assert!(same, "{found:?} {key:?}\n{source}");
            answers[usize::from(found.is_some())] += 1;
        }
    }
    assert!(answers.iter().all(|count| *count > 2), "{answers:?}");
}

/// Names and what each is, for a description whose fields are not those of
/// [`HEAD`]. A structure has the same names.
struct Known(Vec<(&'static str, Value)>);

impl Env for Known {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        let known = self.0.iter().find(|(known, _)| *known == name);
        match (known, name) {
            (Some((_, value)), _) => Ok(value.clone()),
            (None, "_parent" | "h") => Ok(Value::Obj(0)),
            _ => Err(EvalError::UnknownName(name.into())),
        }
    }

    fn member(&self, _: u64, name: &str) -> Result<Value, EvalError> {
        self.name(name)
    }

    fn lists_are_bytes(&self) -> bool {
        true
    }
}

/// Where the arrays stand, and how a condition names them.
#[derive(Clone, Copy, Debug)]
enum Stands {
    Here,
    Above,
    Below,
}

impl Stands {
    const ALL: [Stands; 3] = [Stands::Here, Stands::Above, Stands::Below];
}

/// A description of a number `n`, a string `s`, an array of `count`
/// elements, `all`, whose keys are given, and a field for each condition.
fn with_array(stands: Stands, keys: &str, conds: &[String]) -> String {
    let start = "meta:\n  id: t\n  encoding: UTF-8\nseq:\n  - id: n\n    type: s1\n  \
                 - id: count\n    type: u1\n  - id: s\n    type: strz\n";
    let array = |indent: &str, count: &str| {
        let keys = format!("{keys}\nrepeat: expr\nrepeat-expr: {count}");
        let keys: String = keys
            .lines()
            .map(|key| format!("{indent}  {key}\n"))
            .collect();
        format!("{indent}- id: all\n{keys}")
    };
    match stands {
        Stands::Here => format!("{start}{}{}", array("  ", "count"), fields(conds, "  ")),
        Stands::Above => format!(
            "{start}{}  - id: x\n    type: x\ntypes:\n  x:\n    seq:\n{}",
            array("  ", "count"),
            fields(conds, "      ")
        ),
        Stands::Below => format!(
            "{start}  - id: h\n    type: h\n{}types:\n  h:\n    seq:\n{}",
            fields(conds, "  "),
            array("      ", "_parent.count")
        ),
    }
}

/// Reads arrays of these elements, each with these bytes, and holds every
/// engine to what the conditions are for the expression language.
fn hold_of_arrays(
    (stands, keys): (Stands, &str),
    arrays: &[Vec<(Vec<u8>, Value)>],
    conds: &[String],
) -> [usize; 3] {
    let named = |cond: &String| {
        let of = match stands {
            Stands::Here => return cond.clone(),
            Stands::Above => "_parent.",
            Stands::Below => return cond.replace("all", "h.all"),
        };
        let cond = cond.replace("all", &format!("{of}all"));
        let cond = cond
            .replace("(n ", &format!("({of}n "))
            .replace("[n", &format!("[{of}n"));
        cond.replace(" s", &format!(" {of}s"))
            .replace("[s", &format!("[{of}s"))
    };
    let conds: Vec<String> = conds.iter().map(named).collect();
    let source = with_array(stands, keys, &conds);
    let parsers = parsers(&source);
    let written: Vec<_> = conds.iter().map(|cond| parse(cond).unwrap()).collect();
    let mut answers = [0; 3];
    for (array, s) in arrays.iter().zip(["ab", "b", "", "12"].iter().cycle()) {
        for n in [-1, 0, 1, 2] {
            let values = array.iter().map(|(_, value)| value.clone()).collect();
            let names = Known(vec![
                ("n", Value::Int(n)),
                ("s", Value::Str(s.to_string())),
                ("all", Value::Array(values)),
            ]);
            let head = [&[n as u8, array.len() as u8], s.as_bytes(), b"\0"].concat();
            let bytes = array.iter().map(|(bytes, _)| &bytes[..]);
            let input: Vec<u8> = [&head[..]]
                .into_iter()
                .chain(bytes)
                .collect::<Vec<_>>()
                .concat();
            let each = written.iter().map(|cond| match eval(cond, &names) {
                Ok(Value::Bool(holds)) => Some(holds),
                Ok(other) => panic!("{other:?}"),
                Err(_) => None,
            });
            let expected: Option<Vec<bool>> = each.collect();
            let data = agreed(&parsers, &input);
            let has = |data: &String, at| data.contains(&format!("\"same{at}\""));
            let found = data.map(|data| (0..conds.len()).map(|at| has(&data, at)).collect());
            assert_eq!(found, expected, "{conds:?} of {names:?}\n{source}");
            match found {
                Some(found) => found
                    .iter()
                    .for_each(|held| answers[usize::from(*held)] += 1),
                None => answers[2] += 1,
            }
        }
    }
    answers
}

impl std::fmt::Debug for Known {
    fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.0.fmt(to)
    }
}

/// Every element an expression takes of an array.
const TAKEN: &[&str] = &[
    "all[n]",
    "all[n - 1]",
    "all[0]",
    "all[1]",
    "all.first",
    "all.last",
    "all.min",
    "all.max",
    "(n == 1 ? all : all)[n]",
];

#[test]
fn an_element_that_is_a_string_is_where_it_was_read() {
    let mut answers = Vec::new();
    // Ended by a zero, of so many bytes, and decoded first.
    for (encoding, keys) in [
        ("UTF-8", "type: strz"),
        ("UTF-8", "size: 6\ntype: str\nterminator: 0"),
        ("IBM437", "type: strz\nencoding: IBM437"),
        ("UTF-16LE", "type: strz\nencoding: UTF-16LE"),
        ("Shift_JIS", "size: 8\ntype: strz\nencoding: Shift_JIS"),
    ] {
        let writes = Encoding::named(encoding).unwrap();
        let written = |text: &str| {
            let mut bytes = writes.writings(text, 1).unwrap().remove(0);
            match keys.split_once("size: ") {
                Some((_, size)) => bytes.resize(size[..1].parse().unwrap(), 0),
                None => bytes.extend(writes.writings("\0", 1).unwrap().remove(0)),
            }
            (bytes, Value::Str(text.into()))
        };
        let arrays: [&[&str]; 7] = [
            &["ab", "b", "aa"],
            &["b", "ab", "12"],
            &["", "z"],
            &["12"],
            &[],
            // The first is after the second, and none of these encodings
            // but the first has bytes that say so.
            &["\u{3a9}", "\u{b1}z", "z"],
            &["2", "12", "3", "12", "11"],
        ];
        let arrays = arrays.map(|array| array.iter().map(|text| written(text)).collect());
        // Where another structure has the array, one whose strings stand as
        // they are and one whose strings are written again.
        let stands: &[Stands] = match encoding {
            "UTF-8" if !keys.contains("size") => &[Stands::Here, Stands::Below],
            "UTF-16LE" => &Stands::ALL,
            _ => &[Stands::Here],
        };
        for &stands in stands {
            for taken in TAKEN {
                let conds = [
                    format!("{taken}.length == 2"),
                    format!("{taken} == \"ab\""),
                    format!("{taken} == s"),
                    format!("{taken} < s"),
                    format!("{taken}.reverse == \"ba\""),
                    format!("{taken}.substring(0, 1) == \"a\""),
                ];
                for cond in conds {
                    answers.push(hold_of_arrays((stands, keys), &arrays, &[cond]));
                }
            }
        }
    }
    all_came(answers, 1000);
}

#[test]
fn an_element_that_is_bytes_is_where_it_was_read() {
    let mut answers = Vec::new();
    for (keys, key, zero) in [
        ("size: 2", 0, false),
        ("size: 2\nprocess: xor(0x21)", 0x21, false),
        ("terminator: 0", 0, true),
    ] {
        let arrays: [&[&[u8; 2]]; 5] = [
            &[b"ab", b"xy", b"12"],
            &[b"\xff\x01", b"ab"],
            &[b"12"],
            &[],
            &[b"zz", b"\x80\x80", b"zy", b"12"],
        ];
        let arrays = arrays.map(|array| {
            let read = |bytes: &&[u8; 2]| {
                let mut stand: Vec<u8> = bytes.iter().map(|byte| byte ^ key).collect();
                stand.extend(zero.then_some(0));
                (stand, Value::Bytes(bytes.to_vec()))
            };
            array.iter().map(read).collect()
        });
        let stands: &[Stands] = match key {
            0 => &[Stands::Here],
            _ => &Stands::ALL,
        };
        for &stands in stands {
            for taken in TAKEN {
                let conds = [
                    format!("{taken}.length == 2"),
                    format!("{taken}.first == 0x61"),
                    format!("{taken}.max > 0x70"),
                    format!("{taken}[1] == 0x32"),
                    format!("{taken}[n] < 0x70"),
                    format!("{taken} == [0x61, 0x62]"),
                    format!("{taken} >= [0x31, 0x32, 0x33]"),
                    format!("{taken}.to_s(\"ASCII\") == s"),
                ];
                for cond in conds {
                    answers.push(hold_of_arrays((stands, keys), &arrays, &[cond]));
                }
            }
        }
    }
    all_came(answers, 500);
}

#[test]
fn an_element_of_a_list_is_the_value_written_there() {
    let mut answers = Vec::new();
    for list in [
        r#"["b", "a", "12"]"#,
        "[s, d, n.to_s]",
        r#"[s, "aé", s + d]"#,
        "[s]",
        r#"[d.reverse, s.substring(0, 2)]"#,
        r#"[b, s.to_b("UTF-8")]"#,
        "[b, [0x31, 0x32, 0x33], [0x33]]",
    ] {
        for taken in ["[n]", "[n - 1]", "[0]", ".first", ".last", ".min", ".max"] {
            let value = format!("{list}{taken}");
            let mut conds = vec![format!("{value}.length == 3"), format!("{list}.size == n")];
            if list.contains("b,") {
                conds.extend([format!("{value}[0] > 0x32"), format!("{value} <= b")]);
                conds.push(format!("{value} == [0x31, 0x32, 0x33]"));
            } else {
                conds.extend([format!("{value} == \"12\""), format!("{value} < s")]);
                conds.push(format!("({value} + d) != \"1234\""));
            }
            for cond in conds {
                answers.push(hold_as_they_say(&[cond]));
            }
        }
    }
    all_came(answers, 100);
}

#[test]
fn a_choice_is_the_first_of_its_cases_that_is_the_same_value() {
    const TEXT_CASES: &[&str] = &[
        r#""12""#,
        "s",
        "d",
        "n.to_s",
        "(s + d)",
        r#"b.to_s("ISO-8859-1")"#,
        "s.substring(0, 2)",
        r#"(n > 0 ? s : "zz")"#,
        r#"[s, d, "3"][n]"#,
    ];
    const BYTE_CASES: &[&str] = &[
        "b",
        "[0x31, 0x32, 0x33]",
        r#"s.to_b("UTF-8")"#,
        r#"n.to_s.to_b("ASCII")"#,
        "[b, [0x33]][n - 1]",
    ];
    let mut answers = [0; 5];
    for (at, cases) in [TEXT_CASES, BYTE_CASES].into_iter().enumerate() {
        for on in cases {
            for (first, one) in cases.iter().enumerate() {
                // Three cases, and a default written before the last.
                let next = |by: usize| cases[(first + by) % cases.len()];
                let tried = [*one, next(1), next(3)];
                if tried.iter().all(|case| case.starts_with(['"', '['])) {
                    continue;
                }
                let quoted = |expr: &str| format!("'{expr}'");
                let source = format!(
                    "{HEAD}  - id: x\n    type:\n      switch-on: {}\n      cases:\n        \
                     {}: mark(1)\n        {}: mark(2)\n        _: mark(0)\n        {}: mark(3)\n\
                     types:\n  mark:\n    params:\n      - id: p\n        type: u1\n    seq:\n      \
                     - id: at\n        size: p\n",
                    quoted(on),
                    quoted(tried[0]),
                    quoted(tried[1]),
                    quoted(tried[2]),
                );
                let parsers = parsers(&source);
                for file in &FILES {
                    let names = Names {
                        file,
                        handed: Vec::new(),
                    };
                    let is = |case: &&str| {
                        let same = parse(&format!("{on} == {case}")).unwrap();
                        match eval(&same, &names) {
                            Ok(Value::Bool(same)) => Some(same),
                            Ok(other) => panic!("{other:?}"),
                            Err(_) => None,
                        }
                    };
                    // The value is worked out before any case is, and what
                    // follows the case that it is is not looked at.
                    let there = eval(&parse(on).unwrap(), &names).is_ok();
                    let mut expected = there.then_some(0);
                    for (place, case) in tried.iter().enumerate().take(usize::from(there) * 3) {
                        match is(case) {
                            Some(false) => continue,
                            Some(true) => expected = Some(place + 1),
                            None => expected = None,
                        }
                        break;
                    }
                    let found = agreed(&parsers, &[&file.bytes()[..], b"abc"].concat());
                    let text = ["", "61", "6162", "616263"];
                    let data = expected.map(|at| format!(r#""x":{{"at":"{}"}}}}"#, text[at]));
                    match (&found, &data) {
                        (Some(found), Some(data)) if found.ends_with(data.as_str()) => {}
                        (None, None) => {}
                        _ => panic!("{found:?} {expected:?} {at}\n{source}"),
                    }
                    answers[expected.unwrap_or(4)] += 1;
                }
            }
        }
    }
    assert!(answers.iter().all(|count| *count > 10), "{answers:?}");
}

/// What each structure of [`TREE`] has, by its place in the list: the
/// first is the root.
struct Tree(Vec<Vec<(&'static str, Value)>>);

/// The names of one structure of a tree.
struct Of<'a>(&'a Tree, usize);

impl Env for Of<'_> {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        self.member(self.1 as u64, name)
    }

    fn member(&self, of: u64, name: &str) -> Result<Value, EvalError> {
        let known = &self.0.0[of as usize];
        let value = known.iter().find(|(known, _)| *known == name);
        let unknown = || EvalError::UnknownName(name.into());
        value.map(|(_, value)| value.clone()).ok_or_else(unknown)
    }

    fn lists_are_bytes(&self) -> bool {
        true
    }
}

/// Values that are read, made, computed and handed, in a structure, in an
/// element of an array, and in the one above.
const TREE: &str = "
meta:
  id: t
  encoding: UTF-8
seq:
  - id: n
    type: u1
  - id: s
    type: strz
  - id: b
    size: 2
  - id: strs
    type: strz
    repeat: expr
    repeat-expr: 2
  - id: raws
    size: 2
    repeat: expr
    repeat-expr: 2
  - id: rec
    type: rec
  - id: recs
    type: rec
    repeat: expr
    repeat-expr: 2
OUTSIDE
  - id: inner
    type: 'inner(s + \"1\", rec.vi, b, recs[1].bi)'
instances:
  vi:
    value: 's + \"y\"'
  bi:
    value: 's.to_b(\"UTF-8\")'
types:
  rec:
    seq:
      - id: s
        type: strz
      - id: b
        size: 2
    instances:
      vi:
        value: 's + \"y\"'
      bi:
        value: 's.to_b(\"UTF-8\")'
  inner:
    params:
      - id: p
        type: str
      - id: u
        type: any
      - id: q
        type: bytes
      - id: w
    seq:
      - id: none
        size: 0
INSIDE
";

/// The tree of these bytes, whose strings are `s`, then the two of the
/// array, then one of each structure, and whose bytes are pairs in the same
/// order.
fn tree(n: u8, strings: [&str; 6], pairs: [[u8; 2]; 6]) -> (Tree, Vec<u8>) {
    let text = |text: &str| Value::Str(text.into());
    let rec = |at: usize| {
        vec![
            ("s", text(strings[at])),
            ("b", Value::Bytes(pairs[at].to_vec())),
            ("vi", text(&format!("{}y", strings[at]))),
            ("bi", Value::Bytes(strings[at].as_bytes().to_vec())),
        ]
    };
    let strs = strings[1..3].iter().map(|one| text(one)).collect();
    let raws = pairs[1..3].iter().map(|one| Value::Bytes(one.to_vec()));
    let mut root = rec(0);
    root.extend([
        ("n", Value::Int(n.into())),
        ("strs", Value::Array(strs)),
        ("raws", Value::Array(raws.collect())),
        ("rec", Value::Obj(1)),
        ("recs", Value::Array(vec![Value::Obj(2), Value::Obj(3)])),
    ]);
    let inner = vec![
        ("p", text(&format!("{}1", strings[0]))),
        ("u", text(&format!("{}y", strings[3]))),
        ("q", Value::Bytes(pairs[0].to_vec())),
        ("w", Value::Bytes(strings[5].as_bytes().to_vec())),
        ("_parent", Value::Obj(0)),
        ("_root", Value::Obj(0)),
    ];
    let mut input = vec![n];
    input.extend(strings[0].bytes().chain([0]).chain(pairs[0]));
    (strings[1..3].iter()).for_each(|one| input.extend(one.bytes().chain([0])));
    pairs[1..3].iter().for_each(|one| input.extend(one));
    for at in 3..6 {
        input.extend(strings[at].bytes().chain([0]).chain(pairs[at]));
    }
    let tree = Tree(vec![root, rec(3), rec(4), rec(5), inner]);
    (tree, input)
}

/// Every value that is a string, and every one that is bytes, in the first
/// structure and in the one that is handed some.
const VALUES: [[&[&str]; 2]; 2] = [
    [
        &[
            "s",
            "(s + n.to_s)",
            "vi",
            "strs[n]",
            "strs[1]",
            "strs.last",
            "strs.min",
            "(n == 1 ? s : strs[0])",
            "[s, \"12\", rec.s][n]",
            "[s, \"12\", rec.s].max",
            "rec.s",
            "rec.vi",
            "recs[n].s",
            "recs[1].vi",
            "recs.last.s",
            "s.as<str>",
            "recs[n].vi.as<str>",
            "\"12\"",
        ],
        &[
            "b",
            "s.to_b(\"UTF-16LE\")",
            "bi",
            "raws[n]",
            "raws.first",
            "raws.max",
            "(n == 1 ? b : raws[1])",
            "[b, [0x31, 0x32]][n]",
            "rec.b",
            "rec.bi",
            "recs[n].b",
            "recs[1].bi",
            "recs.first.b",
            "bi.as<bytes>",
            "recs[n].bi.as<bytes>",
            "[0x31, 0x32]",
        ],
    ],
    [
        &[
            "p",
            "u.as<str>",
            "_parent.s",
            "_parent.vi",
            "_parent.strs[1]",
            "_parent.strs[_parent.n]",
            "_parent.strs.max",
            "_root.rec.vi",
            "_parent.recs[1].s",
            "_parent.recs[_parent.n].vi",
        ],
        &[
            "q",
            "w",
            "w.as<bytes>",
            "_parent.b",
            "_parent.bi",
            "_parent.raws[0]",
            "_parent.raws[_parent.n]",
            "_parent.raws.min",
            "_root.rec.bi",
            "_parent.recs[1].b",
            "_parent.recs[_parent.n].bi",
        ],
    ],
];

/// What is asked of a string, and what is asked of bytes, that `V` stands
/// for. `N` is a number that is read.
const ASKED: [&[&str]; 2] = [
    &[
        "V == \"12\"",
        "V < \"ab\"",
        "V.length == 2",
        "V.to_i == 12",
        "V.to_i(16) > 200",
        "V.substring(0, 1) == \"1\"",
        "V.substring(N, 2).length == 1",
        "V.reverse == \"21\"",
        "V + \"x\" == \"12x\"",
        "(V + V).length == 4",
        "f\"{V}{N}\" == \"121\"",
        "V.to_b(\"UTF-8\") == [0x31, 0x32]",
        "V.to_b(\"UTF-16BE\")[1] == 0x31",
        "[V, \"m\"][N] == \"12\"",
        "[\"m\", V].min == \"12\"",
        "(N == 0 ? V : \"b\") >= \"ab\"",
        "V != V.reverse",
    ],
    &[
        "V == [0x31, 0x32]",
        "V < [0x61, 0x62]",
        "V.length == 2",
        "V.first == 0x31",
        "V.last > 0x40",
        "V.min < 0x32",
        "V.max == 0x62",
        "V[1] == 0x32",
        "V[N] == 0x31",
        "V.to_s(\"ASCII\").length == 2",
        "V.to_s(\"ISO-8859-1\") == \"12\"",
        "V.to_s(\"ISO-8859-1\") + \"x\" == \"12x\"",
        "V.to_s(\"ASCII\").to_i == 12",
        "[V, [0x40]][N] == [0x31, 0x32]",
        "[[0x40], V].max > [0x40]",
        "(N == 0 ? V : [1]) != [1]",
        "[V, V][N].first == 0x61",
    ],
];

#[test]
fn every_value_is_asked_all_that_a_value_is_asked() {
    let trees = [
        tree(
            0,
            ["12", "ab", "x", "3", "1", "12"],
            [*b"12", *b"ab", *b"zz", *b"1b", *b"12", *b"ab"],
        ),
        tree(
            1,
            ["ab", "1", "12", "12", "", "1b"],
            [*b"ab", *b"a\xff", *b"12", *b"12", *b"\x80\0", *b"2b"],
        ),
        tree(
            2,
            ["", "12", "12", "é", "ff", "12"],
            [*b"2b", *b"12", *b"12", *b"ab", *b"zz", *b"12"],
        ),
    ];
    let mut answers = [0; 3];
    for (place, values) in VALUES.iter().enumerate() {
        for (sort, values) in values.iter().enumerate() {
            for (value, asked) in values
                .iter()
                .flat_map(|value| ASKED[sort].iter().map(move |asked| (value, asked)))
            {
                let number = ["n", "_parent.n"][place];
                let cond = asked.replace('V', value).replace('N', number);
                let field = |indent| fields(std::slice::from_ref(&cond), indent);
                let source = match place {
                    0 => (TREE.replace("OUTSIDE\n", &field("  "))).replace("INSIDE\n", ""),
                    _ => (TREE.replace("OUTSIDE\n", "")).replace("INSIDE\n", &field("      ")),
                };
                let parsers = parsers(&source);
                let written = parse(&cond).unwrap();
                for (tree, input) in &trees {
                    let expected = match eval(&written, &Of(tree, [0, 4][place])) {
                        Ok(Value::Bool(holds)) => Some(holds),
                        Ok(other) => panic!("{other:?}"),
                        Err(_) => None,
                    };
                    let data = agreed(&parsers, input);
                    let found = data.map(|data| data.contains("\"same0\""));
                    assert_eq!(found, expected, "{cond} in {input:?}");
                    answers[found.map_or(2, usize::from)] += 1;
                }
            }
        }
    }
    assert!(answers.iter().all(|count| *count > 100), "{answers:?}");
}
