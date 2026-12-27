//! Every construct of the grammar of Kaitai Struct, each in a description
//! of its own, over the same bytes: what trame reads of it, what a plan
//! can decide with it, and what is missing.
//!
//! The list follows what the compiler of Kaitai accepts: the keys of a
//! description, the types, the operators and the methods of its
//! expressions, its special names and its encodings, documented or not.
//! What a construct gives was worked out by hand from the bytes.
//!
//! An expression is tried twice: as a computed instance, which the
//! evaluator works out for the data, and as the condition of a field,
//! which a plan decides.
//!
//! A construct that is no expression is a file of `constructs`, whose first
//! lines say its name, what it gives, and `# missing` when trame does not
//! read it yet. What follows is added to the description below. One that
//! starts to work must lose that line, and one that stops fails the test. A
//! missing construct has the name by which trame refuses it, and the test
//! fails when it is refused by another: `grep -rl "^# missing"` says what is
//! left, in the words of who meets it.

use std::collections::BTreeSet;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use trame_cli::{Arg, Engine, Functions, Parser};
use trame_core::lower::lower;
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::looked::{Looked, alike};
use trame_testing::tag;

/// What the descriptions read: `AbcA`, four bytes, the float 1.5, `1234`,
/// 2, -257, then `zyxw` eight times.
fn input() -> Vec<u8> {
    let mut bytes = b"AbcA\x05\x03\x01\x09\x00\x00\xc0\x3f1234\x02\x00\xff\xfe".to_vec();
    bytes.extend(b"zyxw".repeat(8));
    bytes
}

const HEAD: &str = "
meta: {id: t, endian: le, encoding: UTF-8, bit-endian: be}
enums: {e: {2: two, 3: three}}
seq:
  - {id: s, type: str, size: 4}
  - {id: b, size: 4}
  - {id: f, type: f4}
  - {id: d, type: str, size: 4}
  - {id: n, type: u2}
  - {id: neg, type: s2}
";

const TYPES: &str = "
types:
  pt: {seq: [{id: x, type: u1}, {id: y, type: u1}]}
  sub: {seq: [{id: q, type: u1}], instances: {pe: {value: q + 1}}}
";

const INSTANCES: &str = "
instances:
  arr: {pos: 4, type: u1, repeat: expr, repeat-expr: 3}
  strs: {pos: 0, type: str, size: 2, repeat: expr, repeat-expr: 2}
  flts: {pos: 8, type: f4, repeat: expr, repeat-expr: 1}
  pts: {pos: 4, type: pt, repeat: expr, repeat-expr: 2}
  en: {pos: 5, type: u1, enum: e}
  sb: {pos: 4, type: sub, size: 3}
";

fn description(seq: &str, types: &str, instances: &str) -> String {
    format!("{HEAD}{seq}{TYPES}{types}{INSTANCES}{instances}")
}

/// An expression as YAML holds it, whatever is in it.
fn quoted(expr: &str) -> String {
    format!("'{}'", expr.replace('\'', "''"))
}

/// `said` gives what it was handed, in place of the bytes that it decodes:
/// strings are written between `'`. `same` gives those bytes, whatever it
/// is handed.
fn functions() -> Functions {
    let said = |args: &[Arg]| {
        let args: Vec<String> = args.iter().map(|arg| format!("{arg:?}")).collect();
        args.join(" ").replace('"', "'").into_bytes()
    };
    Functions::new()
        .with("said", move |args| {
            let said = said(args);
            Ok(Box::new(move |_: &[u8]| Ok(said.clone())))
        })
        .with("same", |_| Ok(Box::new(|bytes: &[u8]| Ok(bytes.to_vec()))))
}

/// Whether both engines read the description, and give the field this
/// value.
fn given(description: &str, input: &[u8], (field, value): (&str, &str)) -> Result<(), String> {
    let library = Library::alone(import(description).map_err(|error| error.to_string())?);
    let functions = functions();
    let run = |engine| {
        let parser = Parser::new_with(&library, &[], engine, &functions);
        let parser = parser.map_err(|error| error.to_string())?;
        if engine == Engine::Reference {
            let mut looked = Looked::default();
            alike(&parser, &library, &functions, input, &mut looked);
            assert!(looked.files > input.len(), "{description}");
        }
        let data = parser.data(input).map_err(|error| error.to_string())?;
        data.map(|data| data.json).ok_or("no match".to_string())
    };
    let one = run(Engine::Reference)?;
    assert_eq!(run(Engine::Compiled).as_ref(), Ok(&one), "{description}");
    let wanted = format!("\"{field}\":{value}");
    let there = one.match_indices(&wanted).any(|(at, _)| {
        let after = one[at + wanted.len()..].chars().next();
        matches!(after, Some(',' | '}'))
    });
    match there {
        true => Ok(()),
        false => Err(format!(
            "no {wanted} in {one}: {}",
            unread(&library).join("; ")
        )),
    }
}

/// The names that keep the instances of a description from being read.
fn unread(library: &Library) -> Vec<String> {
    let lowered = lower(library).expect("a parser was made of it");
    let names = lowered.why_unread.iter().flatten();
    names.map(|name| name.to_string()).collect()
}

/// Every case gives what it says, but those that are missing.
fn hold(cases: Vec<Case>) {
    let mut seen = BTreeSet::new();
    let mut wrong = Vec::new();
    for case in &cases {
        let (name, (field, value)) = (&case.name, &case.given);
        assert!(seen.insert(name.as_str()), "{name} is there twice");
        let ran = catch_unwind(AssertUnwindSafe(|| {
            given(&case.description, &case.input, (field, value))
        }));
        match ran.unwrap_or_else(|_| panic!("{name} panicked")) {
            Ok(()) if case.missing => wrong.push(format!("{name}: works, and is said missing")),
            Err(why) if case.missing && why.contains(refused_as(name)) => {}
            Err(why) if case.missing => {
                wrong.push(format!("{name}: missing by another name: {why}"))
            }
            Err(why) => wrong.push(format!("{name}: {why}")),
            Ok(()) => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The name by which trame refuses what is missing, when that is how it is
/// named: `sort/what`, which may be followed by what is meant between
/// parentheses.
fn refused_as(name: &str) -> &str {
    match name.contains('/') {
        true => name.split(" (").next().unwrap_or_default(),
        false => "",
    }
}

/// One construct tried.
struct Case {
    name: String,
    description: String,
    input: Vec<u8>,
    /// A field or an instance, and its value in the data.
    given: (String, String),
    /// Whether trame does not read it yet.
    missing: bool,
}

impl Case {
    fn new(name: String, description: String, given: (&str, &str)) -> Case {
        let given = (given.0.to_string(), given.1.to_string());
        Case {
            name,
            description,
            input: input(),
            given,
            missing: false,
        }
    }

    /// A construct as its file writes it.
    fn of(file: &str) -> Case {
        let (said, added): (Vec<&str>, Vec<&str>) =
            file.lines().partition(|line| line.starts_with("# "));
        let said: Vec<&str> = said.iter().map(|line| &line[2..]).collect();
        let gives = said.iter().find_map(|line| line.strip_prefix("gives "));
        let given = gives.and_then(|gives| gives.split_once(": "));
        let mut parts = [
            ("seq:", String::new()),
            ("types:", String::new()),
            ("instances:", String::new()),
        ];
        let mut at = None;
        for line in added {
            match parts.iter().position(|(key, _)| *key == line) {
                Some(part) => at = Some(part),
                None => {
                    let at = at.filter(|_| line.starts_with("  "));
                    let at = at.unwrap_or_else(|| panic!("no place for {line:?} in:\n{file}"));
                    parts[at].1.extend([line, "\n"]);
                }
            }
        }
        let [(_, seq), (_, types), (_, instances)] = &parts;
        let text = description(seq, types, instances);
        let given = given.unwrap_or_else(|| panic!("gives nothing:\n{file}"));
        Case {
            missing: said.contains(&"missing"),
            ..Case::new(said[0].to_string(), text, given)
        }
    }
}

/// The expression as a computed instance: what the data says.
#[tag(slow)]
#[test]
fn an_expression_is_worked_out_in_the_data() {
    let case = |expr: &str, value: &str| {
        let instance = format!("  w: {{value: {}}}\n", quoted(expr));
        let text = description("", "", &instance);
        Case::new(format!("data: {expr}"), text, ("w", value))
    };
    let values = VALUES.iter().map(|(expr, value, _)| case(expr, value));
    let holds = CONDITIONS.iter().map(|expr| case(expr, "true"));
    hold(values.chain(holds).collect());
}

/// The expression as the condition of a field that follows the others: a
/// plan decides with it.
#[tag(slow)]
#[test]
fn an_expression_decides_what_is_read() {
    let case = |expr: &str, holds: &str| {
        let field = format!("  - {{id: w, type: u1, if: {}}}\n", quoted(holds));
        let text = description(&field, "", "");
        Case::new(format!("plan: {expr}"), text, ("w", "122"))
    };
    let values = VALUES.iter();
    let values = values.map(|(expr, _, same)| case(expr, &format!("({expr}) == {same}")));
    let holds = CONDITIONS.iter().map(|expr| case(expr, expr));
    hold(values.chain(holds).collect());
}

#[tag(slow)]
#[test]
fn a_construct_is_read() {
    let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/constructs");
    let files = fs::read_dir(files).unwrap();
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.sort();
    let case = |file: &PathBuf| Case::of(&fs::read_to_string(file).unwrap());
    hold(files.iter().map(case).collect());
}

#[test]
fn a_text_is_read_in_its_encoding() {
    let case = |(encoding, hex, text): &(&str, &str, &str)| {
        let field = format!("{{id: z, type: str, size-eos: true, encoding: {encoding}}}");
        let digits = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
        let whole = format!("meta: {{id: t}}\nseq: [{field}]\n");
        let text = format!("\"{text}\"");
        Case {
            input: (0..hex.len()).step_by(2).map(digits).collect(),
            ..Case::new(format!("text: {encoding}"), whole, ("z", &text))
        }
    };
    hold(ENCODINGS.iter().map(case).collect());
}

#[test]
fn a_function_is_handed_its_arguments() {
    let case = |(args, handed): &(&str, &str)| {
        let process = quoted(&format!("said({args})"));
        let field = format!("  - {{id: z, size: 1, type: words, process: {process}}}\n");
        let words = "  words: {seq: [{id: said, type: str, size-eos: true}]}\n";
        let text = description(&field, words, "");
        let handed = format!("\"{handed}\"");
        Case::new(format!("handed: {args}"), text, ("said", &handed))
    };
    hold(HANDED.iter().map(case).collect());
}

/// The arguments of a function, and what it is handed for them.
const HANDED: &[(&str, &str)] = &[
    ("1, true, 1.5", "Int(1) Bool(true) Float(1.5)"),
    ("n, f, n == 2, en", "Int(2) Float(1.5) Bool(true) Int(3)"),
    ("e::two", "Int(2)"),
    ("\"a\", [1, 2]", "Str('a') Bytes([1, 2])"),
    ("s, b", "Str('AbcA') Bytes([5, 3, 1, 9])"),
    ("s.reverse, n.to_s", "Str('AcbA') Str('2')"),
    ("s + d", "Str('AbcA1234')"),
    ("s.substring(1, 3)", "Str('bc')"),
    (
        "s.to_b(\"UTF-16LE\")",
        "Bytes([65, 0, 98, 0, 99, 0, 65, 0])",
    ),
    ("s.to_b(\"UTF-8\").to_s(\"ASCII\")", "Str('AbcA')"),
    ("strs[1], strs.last", "Str('cA') Str('cA')"),
    ("sb.q, pts[1].y", "Int(5) Int(9)"),
    ("arr", "List([Int(5), Int(3), Int(1)])"),
    ("strs", "List([Str('Ab'), Str('cA')])"),
    ("flts", "List([Float(1.5)])"),
    ("[n, 300]", "List([Int(2), Int(300)])"),
    ("[s, d]", "List([Str('AbcA'), Str('1234')])"),
    ("[b, b]", "List([Bytes([5, 3, 1, 9]), Bytes([5, 3, 1, 9])])"),
    ("[f, 1]", "List([Float(1.5), Float(1.0)])"),
    ("[n == 2, false]", "List([Bool(true), Bool(false)])"),
    ("[sb.q, 2]", "Bytes([5, 2])"),
    ("[sb.q, 2].as<u1[]>", "List([Int(5), Int(2)])"),
    ("n == 2 ? arr : [n]", "List([Int(5), Int(3), Int(1)])"),
];

/// An expression, its value in the data, and its value as an expression that
/// writes it.
const VALUES: &[(&str, &str, &str)] = &[
    ("s.length", "4", "4"),
    ("s.reverse", r#""AcbA""#, r#""AcbA""#),
    ("d.to_i", "1234", "1234"),
    ("d.to_i(16)", "4660", "4660"),
    ("d.to_i(n + 14)", "4660", "4660"),
    ("(s + d).substring(4, 8).to_i(b.max)", "922", "922"),
    ("s.substring(1,3)", r#""bc""#, r#""bc""#),
    (r#"s.to_b("UTF-8")"#, r#""41626341""#, "[65, 98, 99, 65]"),
    (
        r#"s.to_b("UTF-16LE")"#,
        r#""4100620063004100""#,
        "[65, 0, 98, 0, 99, 0, 65, 0]",
    ),
    ("(s + d).length", "8", "8"),
    ("n.to_s", r#""2""#, r#""2""#),
    ("n.to_s.length", "1", "1"),
    ("n.to_s + s", r#""2AbcA""#, r#""2AbcA""#),
    ("s.substring(0,n)", r#""Ab""#, r#""Ab""#),
    ("d.substring(0,2).to_i", "12", "12"),
    ("(s+d).reverse", r#""4321AcbA""#, r#""4321AcbA""#),
    ("(s + d).substring(3,5)", r#""A1""#, r#""A1""#),
    ("s.substring(1,4).length", "3", "3"),
    ("s.reverse.reverse", r#""AbcA""#, r#""AbcA""#),
    ("b.length", "4", "4"),
    ("b.size", "4", "4"),
    ("b.first", "5", "5"),
    ("b.last", "9", "9"),
    ("b.min", "1", "1"),
    ("b.max", "9", "9"),
    ("b[n]", "1", "1"),
    ("b[1]", "3", "3"),
    ("b.index_of(3)", "1", "1"),
    ("b.index_of(77)", "-1", "-1"),
    (
        r#"b.to_s("ASCII")"#,
        r#""\u0005\u0003\u0001\t""#,
        r#""\u0005\u0003\u0001\t""#,
    ),
    (r#"b.to_s("ASCII").length"#, "4", "4"),
    ("f.to_i", "1", "1"),
    ("(f * 2).to_i", "3", "3"),
    ("(f > 1).to_i", "1", "1"),
    ("true.to_i", "1", "1"),
    ("neg", "-257", "-257"),
    ("-neg", "257", "257"),
    ("~n", "-3", "-3"),
    ("neg / 10", "-26", "-26"),
    ("neg % 10", "3", "3"),
    ("n << 3", "16", "16"),
    ("neg >> 1", "-129", "-129"),
    ("n & 3 | 4 ^ 1", "7", "7"),
    ("n / 2.0", "1", "1.0"),
    (r#"n % 2 == 0 ? "e" : "o""#, r#""e""#, r#""e""#),
    ("f + n", "3.5", "3.5"),
    ("f / 2", "0.75", "0.75"),
    ("f - 0.5", "1", "1.0"),
    ("-f", "-1.5", "-1.5"),
    ("arr.size", "3", "3"),
    ("arr.first", "5", "5"),
    ("arr.last", "1", "1"),
    ("arr.min", "1", "1"),
    ("arr.max", "5", "5"),
    ("arr[n]", "1", "1"),
    ("strs.min", r#""Ab""#, r#""Ab""#),
    ("strs.max", r#""cA""#, r#""cA""#),
    ("strs.first", r#""Ab""#, r#""Ab""#),
    ("strs[1]", r#""cA""#, r#""cA""#),
    ("strs[n-1]", r#""cA""#, r#""cA""#),
    ("strs.last.length", "2", "2"),
    ("strs.first + strs.last", r#""AbcA""#, r#""AbcA""#),
    ("flts.max", "1.5", "1.5"),
    ("[n == 2, neg > 0].max", "true", "true"),
    ("[n == 2, neg > 0].min", "false", "false"),
    ("(n == 2) > (neg > 0)", "true", "true"),
    ("flts.first", "1.5", "1.5"),
    ("flts[0] + 1", "2.5", "2.5"),
    ("flts.min - 0.5", "1", "1.0"),
    ("flts.last", "1.5", "1.5"),
    ("flts[n - 2]", "1.5", "1.5"),
    ("pts[1].y", "9", "9"),
    ("pts.last.x", "1", "1"),
    ("pts[n-1].x", "1", "1"),
    ("pts.first.y", "3", "3"),
    ("pts.size", "2", "2"),
    ("en.to_i", "3", "3"),
    ("(n == 2 ? e::two : e::three).to_i", "2", "2"),
    ("sb.q", "5", "5"),
    ("sb.pe", "6", "6"),
    ("sb._io.size", "3", "3"),
    ("sb._io.pos", "1", "1"),
    ("sb._io.eof", "false", "false"),
    ("_io.size", "52", "52"),
    ("sb._parent.n", "2", "2"),
    ("_root.n", "2", "2"),
    ("[1, 2, 3]", r#""010203""#, "[1, 2, 3]"),
    ("[1, 2, 3].max", "3", "3"),
    ("[n, 7].size", "2", "2"),
    ("[300, n]", "[300,2]", "[300,2]"),
    ("[300, n].max", "300", "300"),
    (r#"["a","b"].size"#, "2", "2"),
    (r#"["b", "a"].min"#, r#""a""#, r#""a""#),
    (r#"["a", s].last"#, r#""AbcA""#, r#""AbcA""#),
    ("[1.5, 2.5].max", "2.5", "2.5"),
    ("[f, n].max", "2", "2"),
    ("[f, 0.5, n].min", "0.5", "0.5"),
    ("[3, f].first / 2", "1.5", "1.5"),
    ("[n, 1.5].last", "1.5", "1.5"),
    ("[0.5, f][n - 1]", "1.5", "1.5"),
    ("[0.5, f].size", "2", "2"),
    ("[1, 2][n - 2]", "1", "1"),
    (r#"["x","y"][n-1]"#, r#""y""#, r#""y""#),
    ("[n, 7].first", "2", "2"),
    (
        r#"[1, 2, 3].to_s("ASCII")"#,
        r#""\u0001\u0002\u0003""#,
        r#""\u0001\u0002\u0003""#,
    ),
    (r#"[65, n + 64].to_s("ASCII")"#, r#""AB""#, r#""AB""#),
    (r#"f"a{n}b{s}""#, r#""a2bAbcA""#, r#""a2bAbcA""#),
    (r#"f"{n}".length"#, "1", "1"),
    (r#""a" "b""#, r#""ab""#, r#""ab""#),
    ("'x' + s", r#""xAbcA""#, r#""xAbcA""#),
    (r#""abc".length"#, "3", "3"),
    (r#""abc".reverse"#, r#""cba""#, r#""cba""#),
    (r#""12".to_i"#, "12", "12"),
    (r#""a".to_b("ASCII")"#, r#""61""#, "[97]"),
    ("sizeof<u4>", "4", "4"),
    ("sizeof<pt>", "2", "2"),
    ("bitsizeof<pt>", "16", "16"),
    ("bitsizeof<b3>", "3", "3"),
    ("sizeof<b3>", "1", "1"),
    ("_sizeof > n", "true", "true"),
    ("n._sizeof", "2", "2"),
    ("sb.q._sizeof", "1", "1"),
    ("n.as<u1>", "2", "2"),
    ("n.as<s8>", "2", "2"),
    ("arr.as<u1[]>.size", "3", "3"),
    ("b.as<bytes>.length", "4", "4"),
    ("s.as<str>.length", "4", "4"),
    ("f.as<f8>", "1.5", "1.5"),
    ("true and not false", "true", "true"),
    ("n == 2 or f < 1", "true", "true"),
    ("1_000", "1000", "1000"),
    ("0b1010", "10", "10"),
    ("0o17", "15", "15"),
    ("0xFF_FF", "65535", "65535"),
    ("1e3", "1000", "1000.0"),
    (".5", "0.5", "0.5"),
    ("5. - f", "3.5", "3.5"),
    ("1e1 + n", "12", "12.0"),
    ("0B11 + 0O17 + 0XfF", "273", "273"),
    ("n == 2or false", "true", "true"),
    ("(n == 2)and(neg < 0)", "true", "true"),
    ("::e::three.to_i", "3", "3"),
    ("arr.as<u1[]>[n]", "1", "1"),
    ("b.as<bytes>[1]", "3", "3"),
    ("f.as<f8> + 1", "2.5", "2.5"),
    (r#"s.as<str> == "Abc" "A""#, "true", "true"),
    ("n == 2 ? s : d", r#""AbcA""#, r#""AbcA""#),
    ("(n == 2 ? s : d).length", "4", "4"),
    (
        "n == 2 ? b : [1,2].as<bytes>",
        r#""05030109""#,
        "[5, 3, 1, 9]",
    ),
    ("(n == 2 ? sb : sb).q", "5", "5"),
    ("(n == 2 ? pts[0] : pts[1]).x", "5", "5"),
    ("(n == 2 ? arr : arr)[1]", "3", "3"),
    ("(n == 2 ? pts : pts)[1].y", "9", "9"),
    ("(n == 2 ? arr : [n, 7]).max", "5", "5"),
    ("(n == 3 ? arr : [n, 7])[n-1]", "7", "7"),
    ("(n == 2 ? flts : flts)[n-2] * 2", "3", "3.0"),
    ("(n == 2 ? strs : strs)[1]", r#""cA""#, r#""cA""#),
    ("(n == 2 ? sb._io : _io).size", "3", "3"),
    ("[pts[0], pts[1]][1].y", "9", "9"),
    ("[pts[1], pts[0]].first.x", "1", "1"),
    ("[[1, 2], [3]][0][1]", "2", "2"),
    ("[[1, 2], [3]].size", "2", "2"),
    ("[].as<bytes>.length", "0", "0"),
    ("[].as<u1[]>.size", "0", "0"),
    ("[sb, sb].last.pe", "6", "6"),
    ("f % 1", "0.5", "0.5"),
    ("f % -1", "-0.5", "-0.5"),
    ("-f % 1", "0.5", "0.5"),
    ("-f % 0.4", "0.10000000000000009", "0.10000000000000009"),
    ("n % f", "0.5", "0.5"),
    ("neg % f", "1", "1"),
    ("7.5 % 2", "1.5", "1.5"),
    ("(f * n + 0.25) % n", "1.25", "1.25"),
    ("(neg % f).to_i", "1", "1"),
    ("f % 0 == f % 0", "false", "false"),
    ("+n", "2", "2"),
    ("- n", "-2", "-2"),
    ("e::two.to_i", "2", "2"),
    ("sb._root.n", "2", "2"),
    ("_root._io.size", "52", "52"),
    ("sb.as<sub>.q", "5", "5"),
    ("pts.last.as<pt>.y", "9", "9"),
    (r#""\u0041\101\t""#, r#""AA\t""#, r#""AA\t""#),
    (r"'a\n'", r#""a\\n""#, r#""a\\n""#),
    (r#""\e""#, r#""\u001b""#, r#""\u001b""#),
    (
        r#""\a\b\f\v""#,
        r#""\u0007\u0008\u000c\u000b""#,
        r#""\u0007\u0008\u000c\u000b""#,
    ),
    ("42.", "42", "42.0"),
    ("4.2e-1", "0.42", "0.42"),
    (
        r#"b.to_s("ascii")"#,
        r#""\u0005\u0003\u0001\t""#,
        r#""\u0005\u0003\u0001\t""#,
    ),
    ("d.to_i + n", "1236", "1236"),
    (r#"(d + "5").to_i"#, "12345", "12345"),
    ("d.reverse.to_i", "4321", "4321"),
    ("s.length.to_s", r#""4""#, r#""4""#),
    ("(n + 40).to_s + d", r#""421234""#, r#""421234""#),
    ("neg.to_s", r#""-257""#, r#""-257""#),
];

/// Expressions that hold.
const CONDITIONS: &[&str] = &[
    r#"s == "AbcA""#,
    "s != d",
    r#"s < "B""#,
    r#"s >= "Ab""#,
    "s < d or s > d",
    r#"s + d == "AbcA1234""#,
    r#"s.reverse == "AcbA""#,
    "s.reverse != s",
    r#"n.to_s == "2""#,
    r#"n.to_s + "x" == "2x""#,
    "s.substring(0,1) == s.substring(3,4)",
    "b == [5,3,1,9]",
    "b != [5]",
    "b < [6]",
    "b > [5,3]",
    "b == b",
    r#"b.to_s("UTF-16LE").length == 2"#,
    r#"s.to_b("UTF-8") == [65,98,99,65]"#,
    r#"b == s.to_b("UTF-8") or true"#,
    r#"b.to_s("ASCII") != s"#,
    "[n, 3] == [2, 3]",
    "[n+0] < [3]",
    "[300, n] < [300, 3]",
    "[300, n] > [300]",
    "[n, 3] >= [n]",
    "[1.5, n] == [1.5, 2.0]",
    "(n == 2 ? [n, 3] : [1]) == [2, 3]",
    "arr[0] == 5",
    r#"strs.first == "Ab""#,
    "strs.first < strs.last",
    r#"strs[n-1] == "cA""#,
    "en == e::three",
    "en != e::two",
    "en.to_i > 2",
    "f == 1.5",
    "f != n",
    "f > n - 1",
    "f.to_i == 1",
    "(f > 1) == true",
    "true != false",
    "_io.eof == false",
    "sb._io.pos == 1",
    "e::two == e::two",
    r#"f"{n}" == "2""#,
    r#"f"{s}{n}" == s + n.to_s"#,
    r#"["a", s].last == s"#,
    "(n == 2 ? s : d) == s",
    r#"(n == 2 ? "a" : "b") == "a""#,
    "_io.pos >= 0",
    "n.to_s.to_i == n",
    "d.to_i == 1234",
    "d.to_i(8) == 668",
    "s.length == b.length",
    "b.index_of(1) == 2",
    "(s + d).length == 8",
    "flts.max > 1",
    r#"strs.min == "Ab""#,
    "strs.max.length == 2",
    "strs[n-1].length == n",
    r#"strs[n-1].to_b("UTF-8")[0] == 99"#,
    r#"strs.last + strs.first == "cAAb""#,
    "[s, d].max == s",
    "[n == 2 ? arr : [n, 300], arr].size == 2",
    "[b, [5]].min == [5]",
    "(n == 2 ? b : [1]).max == 9",
    "b[n-1] == 3",
    r#"s.substring(n, n + 1) == "c""#,
    r#"s.to_b("UTF-16BE")[1] == 65"#,
    r#"(s + d).as<str> == "AbcA1234""#,
    "b.as<bytes>.length == 4",
    r#"f"{strs[0]}{d}".length == 6"#,
    r#"n.to_s + n.to_s == "22""#,
    "sizeof<pt> == n",
    "n._sizeof == n",
];

/// An encoding, bytes in it, and their text.
const ENCODINGS: &[(&str, &str, &str)] = &[
    ("ASCII", "4142", "AB"),
    ("UTF-8", "c3a9", "é"),
    ("UTF-16LE", "e900", "é"),
    ("UTF-16BE", "00e9", "é"),
    ("UTF-32LE", "e9000000", "é"),
    ("UTF-32BE", "000000e9", "é"),
    ("IBM437", "82", "é"),
    ("IBM866", "80", "А"),
    ("Shift_JIS", "83418341", "アア"),
    ("Big5", "a4a4", "中"),
    ("EUC-KR", "b0a1", "가"),
    ("ISO-8859-1", "e9", "é"),
    ("ISO-8859-2", "e9", "é"),
    ("ISO-8859-3", "e9", "é"),
    ("ISO-8859-4", "e9", "é"),
    ("ISO-8859-5", "e9", "щ"),
    ("ISO-8859-6", "e9", "ى"),
    ("ISO-8859-7", "e9", "ι"),
    ("ISO-8859-8", "e9", "י"),
    ("ISO-8859-9", "e9", "é"),
    ("ISO-8859-10", "e9", "é"),
    ("ISO-8859-11", "e9", "้"),
    ("ISO-8859-13", "e9", "é"),
    ("ISO-8859-14", "e9", "é"),
    ("ISO-8859-15", "e9", "é"),
    ("ISO-8859-16", "e9", "é"),
    ("windows-1250", "e9", "é"),
    ("windows-1251", "e9", "й"),
    ("windows-1252", "e9", "é"),
    ("windows-1253", "e9", "ι"),
    ("windows-1254", "e9", "é"),
    ("windows-1255", "e9", "י"),
    ("windows-1256", "e9", "é"),
    ("windows-1257", "e9", "é"),
    ("windows-1258", "e9", "é"),
    ("windows-31j", "8341", "ア"),
    ("GB2312", "b0a1", "啊"),
    ("UTF-16", "00e9", "é"),
    ("EUC-JP", "a4a2", "あ"),
    ("cp1252", "e9", "é"),
    // Each by another of its names, and characters of its own.
    ("us-ascii", "7e41", "~A"),
    ("utf8", "f09f9880", "😀"),
    ("csUTF16LE", "3dd800de6100", "😀a"),
    ("UTF-16-BE", "feff0061", "\u{feff}a"),
    ("utf16", "fffee900", "é"),
    ("UTF_16", "feff00e90061", "éa"),
    ("UTF_32LE", "00f60100", "😀"),
    ("UTF32-BE", "0001f60000000061", "😀a"),
    ("UTF-32", "fffe0000e9000000", "é"),
    ("bIG5", "a374a451bb4fc657", "ㄅ十臺灣"),
    ("csBig5", "a4a4a4e52061", "中文 a"),
    ("korean", "c8fef9d3", "힝漢"),
    ("EUC_KR", "c7d1b1b92061", "한국 a"),
    ("iso-ir-149", "a4be", "ㅎ"),
    ("cp932", "87408160b1", "①～ｱ"),
    ("csWindows31J", "889feaa4", "亜熙"),
    ("SJIS", "8191", "￠"),
    ("csGB2312", "a1a4a1aaf7fe", "・―齄"),
    ("GBK", "a1a4a1aab7b1f377", "·—繁體"),
    ("CP936", "814061", "丂a"),
    ("eucJP", "c6fccbdc8eb1", "日本ｱ"),
    ("EUC_JP", "a1c1a1dd", "〜−"),
    ("GB18030", "d6d0a8a69439fc36", "中é😀"),
    ("euc-jp", "8fb0a1", "丂"),
    ("latin1", "80ff", "\u{80}ÿ"),
    ("ISO8859_2", "a3b1", "Łą"),
    ("latin-3", "a6b1", "Ĥħ"),
    ("L4", "a5f9", "Ĩų"),
    ("cyrillic", "b0ef", "Ая"),
    ("ASMO-708", "c7ea", "اي"),
    ("greek", "c1f9", "Αω"),
    ("8859_8", "e0fa", "את"),
    ("latin5", "d0fd", "Ğı"),
    ("iso-ir-157", "a2ff", "Ēĸ"),
    ("TIS-620", "a1e3", "กใ"),
    ("latin7", "a5bf", "„æ"),
    ("iso-celtic", "a1bf", "Ḃṡ"),
    ("ISO8859-15", "a4bd", "€œ"),
    ("latin10", "a5ab", "„«"),
    ("cp1250", "8c9f", "Śź"),
    ("cp1251", "a8b9", "Ё№"),
    ("cswindows1253", "80e1", "€α"),
    ("cp1254", "d0fd", "Ğı"),
    ("cp1255", "a4e0", "₪א"),
    ("cp1256", "818d", "پچ"),
    ("cp1257", "c0fe", "Ąž"),
    ("cp1258", "d0fe", "Đ₫"),
    ("cp437", "e1f6", "ß÷"),
    ("866", "f0b0", "Ё░"),
    ("koi8-r", "c1b3", "аЁ"),
    ("sjis", "88a0b1", "唖ｱ"),
];
