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
//! [`GAPS`] is what trame does not do yet, by name. It holds exactly that:
//! a construct that starts to work must leave the list, and one that stops
//! fails the test. A gap has the name by which trame refuses it, and the
//! test fails when it is refused by another: the list says what is left, in
//! the words of who meets it.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use trame_cli::{Arg, Engine, Functions, Parser};
use trame_core::lower::lower;
use trame_core::model::Library;
use trame_ksy::import::import;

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

/// What is added to the description of the fields above.
struct Whole {
    name: &'static str,
    seq: &'static str,
    types: &'static str,
    instances: &'static str,
    /// A field or an instance, and its value in the data.
    given: (&'static str, &'static str),
}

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

/// The names of what does not work, those that start so in [`GAPS`]
/// expected, with why each does not.
fn hold(kind: &str, cases: Vec<Case>) {
    let expected: BTreeSet<&str> = GAPS
        .iter()
        .filter(|gap| gap.starts_with(kind))
        .copied()
        .collect();
    let mut seen = BTreeSet::new();
    let mut wrong = Vec::new();
    let mut found = BTreeSet::new();
    for case in &cases {
        let (name, (field, value)) = (&case.name, &case.given);
        assert!(seen.insert(name.as_str()), "{name} is there twice");
        let ran = catch_unwind(AssertUnwindSafe(|| {
            given(&case.description, &case.input, (field, value))
        }));
        let ran = ran.unwrap_or_else(|_| panic!("{name} panicked"));
        if let Err(why) = ran {
            found.insert(name.as_str());
            if !expected.contains(name.as_str()) || !why.contains(refused_as(name)) {
                wrong.push(format!("{name}: {why}"));
            }
        }
    }
    let works: Vec<_> = expected.difference(&found).collect();
    let wrong = wrong.join("\n");
    assert!(
        wrong.is_empty(),
        "no longer works, or not so named:\n{wrong}"
    );
    assert!(works.is_empty(), "works, take it out of GAPS: {works:#?}");
}

/// The name by which trame refuses a gap, when that is how it is named:
/// `sort/what`, which may be followed by what is meant between parentheses.
fn refused_as(gap: &str) -> &str {
    let (_, name) = gap.split_once("read: ").unwrap_or_default();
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
}

impl Case {
    fn new(name: String, description: String, given: (&str, &str)) -> Case {
        let given = (given.0.to_string(), given.1.to_string());
        Case {
            name,
            description,
            input: input(),
            given,
        }
    }
}

/// The expression as a computed instance: what the data says.
#[test]
fn an_expression_is_worked_out_in_the_data() {
    let case = |expr: &str, value: &str| {
        let instance = format!("  w: {{value: {}}}\n", quoted(expr));
        let text = description("", "", &instance);
        Case::new(format!("data: {expr}"), text, ("w", value))
    };
    let values = VALUES.iter().map(|(expr, value, _)| case(expr, value));
    let holds = CONDITIONS.iter().map(|expr| case(expr, "true"));
    hold("data: ", values.chain(holds).collect());
}

/// The expression as the condition of a field that follows the others: a
/// plan decides with it.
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
    hold("plan: ", values.chain(holds).collect());
}

#[test]
fn a_construct_is_read() {
    let case = |whole: &Whole| {
        let text = description(whole.seq, whole.types, whole.instances);
        Case::new(format!("read: {}", whole.name), text, whole.given)
    };
    hold("read: ", WHOLES.iter().chain(LEFT).map(case).collect());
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
    hold("text: ", ENCODINGS.iter().map(case).collect());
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
    hold("handed: ", HANDED.iter().map(case).collect());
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

/// Constructs that take more than an expression.
const WHOLES: &[Whole] = &[
    // A field counts whatever its condition: so the compiler does.
    Whole {
        name: "_sizeof of a type with conditions",
        seq: "  - {id: z, type: ch}",
        types: "  ch: {seq: [{id: v, type: u1, if: _sizeof == 3}, {id: k, type: u2, if: v == 0}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "terminator consume false",
        seq: r"  - {id: z, terminator: 0x78, consume: false}
  - {id: z2, type: str, size: 1}",
        types: "",
        instances: "",
        given: ("z2", r#""x""#),
    },
    Whole {
        name: "terminator include",
        seq: "  - {id: z, terminator: 0x78, include: true}",
        types: "",
        instances: "",
        given: ("z", r#""7a7978""#),
    },
    Whole {
        name: "terminator kept and left",
        seq: r"  - {id: z, terminator: 0x78, include: true, consume: false}
",
        types: "",
        instances: "",
        given: ("z", r#""7a7978""#),
    },
    Whole {
        name: "after a terminator kept and left",
        seq: r"  - {id: x, terminator: 0x78, include: true, consume: false}
  - {id: z, type: u1}
",
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "terminator eos-error false",
        seq: "  - {id: z, terminator: 0x01, eos-error: false}",
        types: "",
        instances: "",
        given: (
            "z",
            r#""7a7978777a7978777a7978777a7978777a7978777a7978777a7978777a797877""#,
        ),
    },
    Whole {
        name: "size + terminator + pad",
        seq: "  - {id: z, size: 8, terminator: 0x77, pad-right: 0x77}",
        types: "",
        instances: "",
        given: ("z", r#""7a7978""#),
    },
    Whole {
        name: "type with terminator",
        seq: "  - {id: z, type: sub, terminator: 0x77}",
        types: "",
        instances: "",
        given: ("z", r#"{"q":122,"pe":123}"#),
    },
    Whole {
        name: "contents",
        seq: "  - {id: z, contents: [zy, 0x78]}",
        types: "",
        instances: "",
        given: ("z", r#""7a7978""#),
    },
    Whole {
        name: "contents size terminator",
        seq: "  - {id: z, contents: zy, size: 9, terminator: 0x7a}
  - {id: z2, type: u1}",
        types: "",
        instances: "",
        given: ("z2", "120"),
    },
    Whole {
        name: "number terminator",
        seq: "  - {id: z, type: u1, terminator: 0x77, consume: false}
  - {id: z2, type: u1}",
        types: "",
        instances: "",
        given: ("z2", "121"),
    },
    Whole {
        name: "contents string",
        seq: "  - {id: z, contents: zyx}",
        types: "",
        instances: "",
        given: ("z", r#""7a7978""#),
    },
    Whole {
        name: "switch no size",
        seq: "  - {id: z, type: {switch-on: n, cases: {2: u1, _: u2}}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch on string",
        seq: r#"  - {id: z, type: {switch-on: s, cases: {'"AbcA"': u1, _: u2}}}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch on made string",
        seq: r#"  - {id: z, type: {switch-on: s + "x", cases: {'"AbcAx"': u1, _: u2}}}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch on enum",
        seq: r#"  - {id: z, type: {switch-on: en, cases: {"e::three": u1, _: u2}}}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch on bytes",
        seq: r#"  - {id: z, type: {switch-on: b, cases: {"[5,3,1,9]": u1, _: u2}}}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch on bool",
        seq: "  - {id: z, type: {switch-on: n == 2, cases: {true: u1, false: u2}}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch on float",
        seq: "  - {id: z, type: {switch-on: f, cases: {1.5: u1, _: u2}}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch case computed",
        seq: "  - {id: z, type: {switch-on: n, cases: {neg: u2, n: u1}}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch float case computed",
        seq: "  - {id: z, type: {switch-on: f, cases: {_: u2, n / 2.0: u4, n - 0.5: u1}}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch case computed else",
        seq: "  - {id: z, type: {switch-on: n, cases: {neg: u4, _: u1, n + 1: u2}}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch case computed bool",
        seq: "  - {id: z, type: {switch-on: n > 1, cases: {n == 3: u2, n == 2: u1}}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch case computed on a structure",
        seq: "  - {id: z, type: {switch-on: n, cases: {n + 5: u1, n: sub}}}",
        types: "",
        instances: "",
        given: ("z", r#"{"q":122,"pe":123}"#),
    },
    Whole {
        name: "switch case computed string",
        seq: "  - {id: z, type: {switch-on: s, cases: {d: u2, s: u1}}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch case computed bytes",
        seq: r#"  - {id: z, type: {switch-on: b, cases: {'s.to_b("UTF-8")': u2, b: u1}}}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch case made",
        seq: r#"  - {id: z, type: {switch-on: s + d, cases: {'"a"': u2, 'strs[n - 2] + "cA" + d': u1}}}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "repeat-until cast",
        seq: r#"  - {id: z, type: str, size: 1, repeat: until, repeat-until: '_.as<str> == "y"'}"#,
        types: "",
        instances: "",
        given: ("z", r#"["z","y"]"#),
    },
    Whole {
        name: "string made of where it was first asked for",
        seq: r#"  - {id: v, size: ve.length - 1}
  - {id: z, size: 've == "b20" ? 3 : 1'}"#,
        types: "",
        instances: r#"  ve: {value: '"b" + _io.pos.to_s'}"#,
        given: ("z", r#""78777a""#),
    },
    Whole {
        name: "index_of in bytes made",
        seq: r#"  - {id: z, size: '(s + "bc").to_b("ASCII").index_of(99)'}"#,
        types: "",
        instances: "",
        given: ("z", r#""7a79""#),
    },
    Whole {
        name: "repeat-until string made",
        seq: r#"  - {id: z, type: str, size: 1, repeat: until, repeat-until: '_ + "y" == "yy"'}"#,
        types: "",
        instances: "",
        given: ("z", r#"["z","y"]"#),
    },
    Whole {
        name: "valid min string made",
        seq: r#"  - {id: z, type: str, size: 4, valid: {min: 's + "z"', max: '"zz"'}}"#,
        types: "",
        instances: "",
        given: ("z", r#""zyxw""#),
    },
    Whole {
        name: "valid of decoded bytes",
        seq: "  - {id: z, size: 2, process: xor(1), valid: '[0x7b, 0x78]'}",
        types: "",
        instances: "",
        given: ("z", r#""7b78""#),
    },
    Whole {
        name: "decoded bytes in a condition",
        seq: "  - {id: v, size: 2, process: xor(1)}
  - {id: z, type: u1, if: 'v == [0x7b, 0x78]'}",
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "param element of strings",
        seq: "  - {id: z, type: 'pa(strs[n - 1])'}",
        types: "  pa: {params: [{id: p, type: str}], seq: [{id: v, type: u1, if: p.length == 2}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "string made in another type",
        seq: r#"  - {id: v, type: pa(s)}
  - {id: z, type: u1, if: 'v.g == "AbcA!" and v.g.length == 5'}"#,
        types: r#"  pa: {params: [{id: p, type: str}], instances: {g: {value: 'p + "!"'}}}"#,
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "process xor made",
        seq: r#"  - {id: z, size: 4, process: 'xor(s.to_b("UTF-8"))'}"#,
        types: "",
        instances: "",
        given: ("z", r#""3b1b1b36""#),
    },
    Whole {
        name: "switch _on",
        seq: r#"  - {id: z, type: {switch-on: n, cases: {2: "pa(_on)", _: u2}}}"#,
        types: "  pa: {params: [{id: p, type: u2}], instances: {v: {value: p}}}",
        instances: "",
        given: ("z", r#"{"v":2}"#),
    },
    Whole {
        name: "switch _on in an expression",
        seq: r#"  - {id: z, type: {switch-on: n + 1, cases: {3: "pa(_on * 2)"}}}"#,
        types: "  pa: {params: [{id: p, type: u1}], seq: [{id: v, size: p - 4}]}",
        instances: "",
        given: ("z", r#"{"v":"7a79"}"#),
    },
    Whole {
        name: "repeat until _",
        seq: "  - {id: z, type: u1, repeat: until, repeat-until: _ == 0x78}",
        types: "",
        instances: "",
        given: ("z", "[122,121,120]"),
    },
    Whole {
        name: "repeat until _ string",
        seq: r#"  - {id: z, type: str, size: 1, repeat: until, repeat-until: _ == "x"}"#,
        types: "",
        instances: "",
        given: ("z", r#"["z","y","x"]"#),
    },
    Whole {
        name: "repeat until _ struct",
        seq: "  - {id: z, type: sub, repeat: until, repeat-until: _.pe == 0x79}",
        types: "",
        instances: "",
        given: (
            "z",
            r#"[{"q":122,"pe":123},{"q":121,"pe":122},{"q":120,"pe":121}]"#,
        ),
    },
    Whole {
        name: "repeat until _index",
        seq: "  - {id: z, type: u1, repeat: until, repeat-until: _index == 1}",
        types: "",
        instances: "",
        given: ("z", "[122,121]"),
    },
    Whole {
        name: "_index in size",
        seq: "  - {id: z, size: _index + 1, repeat: expr, repeat-expr: 2}",
        types: "",
        instances: "",
        given: ("z", r#"["7a","7978"]"#),
    },
    Whole {
        name: "_index in args",
        seq: "  - {id: z, type: pa(_index), repeat: expr, repeat-expr: 2}",
        types: "  pa: {params: [{id: p, type: u2}], instances: {v: {value: p}}}",
        instances: "",
        given: ("z", r#"[{"v":0},{"v":1}]"#),
    },
    Whole {
        name: "if with size-eos",
        seq: "  - {id: z, size-eos: true, if: n == 2}",
        types: "",
        instances: "",
        given: (
            "z",
            r#""7a7978777a7978777a7978777a7978777a7978777a7978777a7978777a797877""#,
        ),
    },
    Whole {
        name: "valid string",
        seq: r#"  - {id: z, type: str, size: 1, valid: '"z"'}"#,
        types: "",
        instances: "",
        given: ("z", r#""z""#),
    },
    Whole {
        name: "valid string other field",
        seq: r"  - {id: z, type: str, size: 4}
  - {id: z2, type: str, size: 4, valid: z}",
        types: "",
        instances: "",
        given: ("z2", r#""zyxw""#),
    },
    Whole {
        name: "valid string min",
        seq: r#"  - {id: z, type: str, size: 1, valid: {min: '"a"'}}"#,
        types: "",
        instances: "",
        given: ("z", r#""z""#),
    },
    Whole {
        name: "valid string any-of",
        seq: r#"  - {id: z, type: str, size: 1, valid: {any-of: ['"a"', '"z"']}}"#,
        types: "",
        instances: "",
        given: ("z", r#""z""#),
    },
    Whole {
        name: "valid string expr",
        seq: "  - {id: z, type: str, size: 1, valid: {expr: _ != s}}",
        types: "",
        instances: "",
        given: ("z", r#""z""#),
    },
    Whole {
        name: "valid bytes",
        seq: r#"  - {id: z, size: 2, valid: "[0x7a, 0x79]"}"#,
        types: "",
        instances: "",
        given: ("z", r#""7a79""#),
    },
    Whole {
        name: "valid bytes other field",
        seq: r"  - {id: z, size: 4}
  - {id: z2, size: 4, valid: z}",
        types: "",
        instances: "",
        given: ("z2", r#""7a797877""#),
    },
    Whole {
        name: "valid bytes min",
        seq: r#"  - {id: z, size: 2, valid: {min: "[0x7a]"}}"#,
        types: "",
        instances: "",
        given: ("z", r#""7a79""#),
    },
    Whole {
        name: "valid float",
        seq: "",
        types: "",
        instances: "  z: {pos: 8, type: f4, valid: {min: 0.5}}",
        given: ("z", "1.5"),
    },
    Whole {
        name: "valid enum",
        seq: "",
        types: "",
        instances: r#"  z: {pos: 5, type: u1, enum: e, valid: {any-of: ["e::two", "e::three"]}}"#,
        given: ("z", r#"{"name":"three","value":3}"#),
    },
    Whole {
        name: "valid in-enum",
        seq: "",
        types: "",
        instances: "  z: {pos: 5, type: u1, enum: e, valid: {in-enum: true}}",
        given: ("z", r#"{"name":"three","value":3}"#),
    },
    Whole {
        name: "valid eq expr",
        seq: "  - {id: z, type: u1, valid: {eq: n + 120}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "param string",
        seq: "  - {id: z, type: pa(s)}",
        types: "  pa: {params: [{id: p, type: str}], instances: {v: {value: p.length}}}",
        instances: "",
        given: ("z", r#"{"v":4}"#),
    },
    Whole {
        name: "param string made",
        seq: "  - {id: z, type: pa(s + d)}",
        types: "  pa: {params: [{id: p, type: str}], instances: {v: {value: p.length}}}",
        instances: "",
        given: ("z", r#"{"v":8}"#),
    },
    Whole {
        name: "param string literal",
        seq: r#"  - {id: z, type: 'pa("abc")'}"#,
        types: "  pa: {params: [{id: p, type: str}], instances: {v: {value: p.length}}}",
        instances: "",
        given: ("z", r#"{"v":3}"#),
    },
    Whole {
        name: "param string used in if",
        seq: "  - {id: z, type: pa(s)}",
        types: r#"  pa: {params: [{id: p, type: str}], seq: [{id: v, type: u1, if: p == "AbcA"}]}"#,
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param bytes",
        seq: "  - {id: z, type: pa(b)}",
        types: "  pa: {params: [{id: p, type: bytes}], seq: [{id: v, size: p.length}]}",
        instances: "",
        given: ("z", r#"{"v":"7a797877"}"#),
    },
    Whole {
        name: "param bytes no type",
        seq: "  - {id: z, type: pa(b)}",
        types: "  pa: {params: [{id: p}], seq: [{id: v, size: p.length}]}",
        instances: "",
        given: ("z", r#"{"v":"7a797877"}"#),
    },
    Whole {
        name: "param float",
        seq: "  - {id: z, type: pa(f)}",
        types: "  pa: {params: [{id: p, type: f8}], seq: [{id: v, type: u1, if: p > 1.0}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param bool",
        seq: "  - {id: z, type: pa(n == 2)}",
        types: "  pa: {params: [{id: p, type: bool}], seq: [{id: v, type: u1, if: p}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param enum",
        seq: "  - {id: z, type: pa(en)}",
        types: "  pa: {params: [{id: p, type: u1, enum: e}], seq: [{id: v, type: u1, if: p == e::three}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param no name",
        seq: "  - {id: z, type: pa(n)}",
        types: "  pa: {params: [{type: u1}], seq: [{id: v, type: u1}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param struct",
        seq: "  - {id: z, type: pa(sb)}",
        types: "  pa: {params: [{id: p, type: sub}], seq: [{id: v, type: u1, if: p.q == 5}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param struct any",
        seq: "  - {id: z, type: pa(sb)}",
        types: "  pa: {params: [{id: p, type: struct}], seq: [{id: v, type: u1, if: p.as<sub>.q == 5}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param any",
        seq: "  - {id: z, type: pa(n)}",
        types: "  pa: {params: [{id: p, type: any}], seq: [{id: v, type: u1}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param io",
        seq: "  - {id: z, type: pa(_io)}",
        types: "  pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1}], instances: {w: {io: p, pos: 0, type: u1}}}",
        instances: "",
        given: ("z", r#"{"v":122,"w":65}"#),
    },
    Whole {
        name: "param io of sub",
        seq: "  - {id: z, type: pa(sb._io)}",
        types: "  pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1}], instances: {w: {io: p, pos: 0, type: u1}}}",
        instances: "",
        given: ("z", r#"{"v":122,"w":5}"#),
    },
    Whole {
        name: "param array int",
        seq: "  - {id: z, type: pa(arr)}",
        types: r#"  pa: {params: [{id: p, type: "u1[]"}], seq: [{id: v, type: u1, if: 'p[1] == 3'}]}"#,
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param array str",
        seq: "  - {id: z, type: pa(strs)}",
        types: r#"  pa: {params: [{id: p, type: "str[]"}], seq: [{id: v, type: u1, if: 'p[0] == "Ab"'}]}"#,
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param array struct",
        seq: "  - {id: z, type: pa(pts)}",
        types: r#"  pa: {params: [{id: p, type: "pt[]"}], seq: [{id: v, type: u1, if: 'p[0].x == 5'}]}"#,
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param array list",
        seq: r#"  - {id: z, type: "pa([300, 2])"}"#,
        types: r#"  pa: {params: [{id: p, type: "u2[]"}], seq: [{id: v, type: u1, if: 'p[0] == 300'}]}"#,
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param array bytes",
        seq: r#"  - {id: z, type: "pa([b, b])"}"#,
        types: r#"  pa: {params: [{id: p, type: "bytes[]"}], seq: [{id: v, type: u1, if: 'p[0] == b0'}, {id: k, type: u1, if: p.size == 2}], instances: {b0: {value: "[5,3,1,9].as<bytes>"}}}"#,
        instances: "",
        given: ("z", r#"{"v":122,"k":121,"b0":"05030109"}"#),
    },
    Whole {
        name: "parent false",
        seq: "  - {id: z, type: sub, parent: false}",
        types: "",
        instances: "",
        given: ("z", r#"{"q":122,"pe":123}"#),
    },
    Whole {
        name: "parent expr",
        seq: "  - {id: z, type: ch, parent: sb}",
        types: "  ch: {seq: [{id: v, type: u1, if: _parent.q == 5}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "process xor const",
        seq: "  - {id: z, size: 2, process: xor(0x01)}",
        types: "",
        instances: "",
        given: ("z", r#""7b78""#),
    },
    Whole {
        name: "process xor field",
        seq: "  - {id: z, size: 2, process: xor(b)}",
        types: "",
        instances: "",
        given: ("z", r#""7f7a""#),
    },
    Whole {
        name: "process xor list",
        seq: r#"  - {id: z, size: 2, process: "xor([1, 2])"}"#,
        types: "",
        instances: "",
        given: ("z", r#""7b7b""#),
    },
    Whole {
        name: "process xor list computed",
        seq: r#"  - {id: z, size: 2, process: "xor([n, 2])"}"#,
        types: "",
        instances: "",
        given: ("z", r#""787b""#),
    },
    Whole {
        name: "process rol",
        seq: "  - {id: z, size: 2, process: rol(n)}",
        types: "",
        instances: "",
        given: ("z", r#""e9e5""#),
    },
    Whole {
        name: "process ror",
        seq: "  - {id: z, size: 2, process: ror(1)}",
        types: "",
        instances: "",
        given: ("z", r#""3dbc""#),
    },
    Whole {
        name: "process xor ternary",
        seq: r#"  - {id: z, size: 2, process: "xor(n == 2 ? b : [1].as<bytes>)"}"#,
        types: "",
        instances: "",
        given: ("z", r#""7f7a""#),
    },
    Whole {
        name: "instance io",
        seq: "  - {id: z, type: sub, size: 2}",
        types: "",
        instances: "  w: {io: z._io, pos: 1, type: u1}",
        given: ("w", "121"),
    },
    Whole {
        name: "instance io of processed",
        seq: "  - {id: z, type: sub, size: 2, process: xor(1)}",
        types: "",
        instances: "  w: {io: z._io, pos: 1, type: u1}",
        given: ("w", "120"),
    },
    Whole {
        name: "instance io from inside processed to the root and back",
        seq: "  - {id: z, type: inn, size: 2, process: xor(1)}",
        types: "  inn: {instances: {out: {io: _root._io, pos: 4, type: far}}}
  far: {seq: [{id: a, type: u1}], instances: {w: {io: _parent._io, pos: a - 4, type: u1}}}
",
        instances: "",
        given: ("out", r#"{"a":5,"w":120}"#),
    },
    Whole {
        name: "instance io through two levels of process",
        seq: "  - {id: z, type: lev, size: 4, process: xor(1)}",
        types: "  lev: {seq: [{id: a, type: u1}, {id: m, type: sub, size: 2, process: xor(2)}]}
",
        instances: "  w: {io: z.m._io, pos: 1, type: u1}",
        given: ("w", "123"),
    },
    Whole {
        name: "instance io of processed element by a computed index",
        seq: "  - {id: z, type: sub, size: 2, process: xor(1), repeat: expr, repeat-expr: 2}",
        types: "",
        instances: r#"  w: {io: "z[n - 1]._io", pos: 1, type: u1}"#,
        given: ("w", "118"),
    },
    Whole {
        name: "param io of processed",
        seq: "  - {id: z, type: sub, size: 2, process: xor(1)}
  - {id: k, type: far(z._io)}",
        types: "  far: {params: [{id: st, type: io}], instances: {w: {io: st, pos: 1, type: u1}}}
",
        instances: "",
        given: ("k", r#"{"w":120}"#),
    },
    Whole {
        name: "size and pos of the io of processed in a condition",
        seq: "  - {id: z, type: sub, size: 3, process: xor(1)}
  - {id: w, type: u1, if: z._io.size == 3 and z._io.pos == 1}",
        types: "",
        instances: "",
        given: ("w", "119"),
    },
    Whole {
        name: "pos and eof of the io of an element in a condition",
        seq: "  - {id: z, type: sub, size: 3, repeat: expr, repeat-expr: 1}
  - {id: w, type: u1, if: 'z[0]._io.pos == 1 and not z.last._io.eof'}",
        types: "",
        instances: "",
        given: ("w", "119"),
    },
    Whole {
        name: "pos of the io of the parent, which is the same",
        seq: "  - {id: z, type: ch}",
        types: "  ch: {seq: [{id: v, type: u1}, {id: w, type: u1, if: _parent._io.pos == _io.pos}]}",
        instances: "",
        given: ("z", r#"{"v":122,"w":121}"#),
    },
    Whole {
        name: "size of the io of processed element in a condition",
        seq:
            "  - {id: z, type: sub, size: n + _index, process: xor(1), repeat: expr, repeat-expr: 2}
  - {id: w, type: u1, if: 'z[n - 1]._io.size == 3'}",
        types: "",
        instances: "",
        given: ("w", "121"),
    },
    Whole {
        name: "processed bytes compared with bytes",
        seq: "  - {id: z, size: 4, process: xor(0)}
  - {id: v, size: 4}
  - {id: w, type: u1, if: z == v}",
        types: "",
        instances: "",
        given: ("w", "122"),
    },
    Whole {
        name: "processed bytes measured in a condition",
        seq: "  - {id: z, size: 4, process: xor(1)}
  - {id: w, type: u1, if: 'z.size == 4 and z[n] == 0x79 and z.max == 0x7b'}",
        types: "",
        instances: "",
        given: ("w", "122"),
    },
    Whole {
        name: "instance io of element",
        seq: "  - {id: z, type: sub, size: 2, repeat: expr, repeat-expr: 2}",
        types: "",
        instances: r#"  w: {io: "z[1]._io", pos: 1, type: u1}"#,
        given: ("w", "119"),
    },
    Whole {
        name: "instance io root",
        seq: "",
        types: "  ch: {seq: [{id: v, type: u1}], instances: {w: {io: _root._io, pos: 0, type: u1}}}",
        instances: "  z: {pos: 20, type: ch, size: 1}",
        given: ("z", r#"{"v":122,"w":65}"#),
    },
    Whole {
        name: "instance io parent",
        seq: "",
        types: "  ch: {seq: [{id: v, type: u1}], instances: {w: {io: _parent._io, pos: 1, type: u1}}}",
        instances: "  z: {pos: 20, type: ch, size: 1}",
        given: ("z", r#"{"v":122,"w":98}"#),
    },
    Whole {
        name: "instance io chosen",
        seq: "  - {id: z, type: sub, size: 2}",
        types: "",
        instances: r#"  w: {io: "n == 2 ? z._io : _io", pos: 1, type: u1}"#,
        given: ("w", "121"),
    },
    Whole {
        name: "value instance of io",
        seq: "",
        types: "",
        instances: r"  mio: {value: sb._io}
  w: {io: mio, pos: 0, type: u1}",
        given: ("w", "5"),
    },
    Whole {
        name: "instance no pos",
        seq: "",
        types: "",
        instances: "  w: {type: u1}",
        given: ("w", "122"),
    },
    Whole {
        name: "instance no pos asked for by a field",
        seq: "  - {id: z, type: u1, if: w == 122}",
        types: "",
        instances: "  w: {type: u1}",
        given: ("z", "121"),
    },
    Whole {
        name: "instances no pos in a type",
        seq: "  - {id: z, type: np, size: 5}",
        types: "  np: {seq: [{id: v, type: u1}], instances: {w: {type: u2}, k: {type: u1}}}",
        instances: "",
        given: ("z", r#"{"v":122,"w":30841,"k":119}"#),
    },
    Whole {
        name: "instance repeat",
        seq: "",
        types: "",
        instances: "  w: {pos: 4, type: u1, repeat: until, repeat-until: _ == 1}",
        given: ("w", "[5,3,1]"),
    },
    Whole {
        name: "instance recursive",
        seq: "",
        types: "",
        instances: "  w: {pos: 4, type: t, if: false}",
        given: ("n", "2"),
    },
    Whole {
        name: "type self recursive",
        seq: "  - {id: z, type: rec}",
        types: "  rec: {seq: [{id: v, type: u1}, {id: nx, type: rec, if: v != 0x78}]}",
        instances: "",
        given: ("z", r#"{"v":122,"nx":{"v":121,"nx":{"v":120}}}"#),
    },
    Whole {
        name: "endian switch",
        seq: "  - {id: z, type: es}",
        types: "  es: {meta: {endian: {switch-on: _root.n, cases: {2: be, _: le}}}, seq: [{id: v, type: u2}]}",
        instances: "",
        given: ("z", r#"{"v":31353}"#),
    },
    Whole {
        name: "bits be",
        seq: r"  - {id: z, type: b3}
  - {id: z2, type: b5}",
        types: "",
        instances: "",
        given: ("z2", "26"),
    },
    Whole {
        name: "bits le",
        seq: r"  - {id: z, type: b3le}
  - {id: z2, type: b5le}",
        types: "",
        instances: "",
        given: ("z2", "15"),
    },
    Whole {
        name: "bits enum",
        seq: "  - {id: z, type: b2, enum: e}",
        types: "",
        instances: "",
        given: ("z", "1"),
    },
    Whole {
        name: "enum bool b1",
        seq: "  - {id: z, type: b1, enum: bb::eb}",
        types: "  bb: {enums: {eb: {0: no, 1: yes}}}",
        instances: "",
        // The words are booleans in YAML 1.1, and the names are theirs.
        given: ("z", r#"{"name":"false","value":0}"#),
    },
    Whole {
        name: "str utf16 up to a zero byte",
        seq: r"  - {id: x, size: 32}
",
        types: "",
        instances: "  z: {pos: 7, type: str, encoding: UTF-16BE, terminator: 0}",
        given: ("z", "{\"encoding\":\"UTF-16BE\",\"bytes\":\"09\"}"),
    },
    Whole {
        name: "a path of types that goes outwards",
        seq: "  - {id: z, type: \"pt::sub\"}",
        types: "",
        instances: "",
        given: ("z", r#"{"q":122,"pe":123}"#),
    },
    Whole {
        name: "strz utf16",
        seq: "  - {id: z, type: strz, encoding: UTF-16LE, eos-error: false}",
        types: "",
        instances: "",
        given: ("z", r#""祺睸祺睸祺睸祺睸祺睸祺睸祺睸祺睸""#),
    },
    Whole {
        name: "zero-copy",
        seq: "",
        types: "  zc: {meta: {ks-zero-copy-substream: false}, seq: [{id: v, type: u1}]}",
        instances: "",
        given: ("n", "2"),
    },
    Whole {
        name: "to-string",
        seq: "",
        types: r"  ts: {to-string: v.to_s, seq: [{id: v, type: u1}]}
",
        instances: "",
        given: ("n", "2"),
    },
    Whole {
        name: "value struct",
        seq: "",
        types: "",
        instances: "  w: {value: sb}",
        given: ("w", r#"{"path":"sb"}"#),
    },
    Whole {
        name: "value array",
        seq: "",
        types: "",
        instances: "  w: {value: arr}",
        given: ("w", "[5,3,1]"),
    },
    Whole {
        name: "value if",
        seq: "",
        types: "",
        instances: r"  w: {value: 1, if: n == 3}
  w2: {value: 2, if: n == 2}",
        given: ("w2", "2"),
    },
    Whole {
        name: "value enum",
        seq: "",
        types: "",
        instances: "  w: {value: n, enum: e}",
        given: ("w", r#"{"name":"two","value":2}"#),
    },
    Whole {
        name: "size-eos in sub",
        seq: "  - {id: z, size: 3, type: se}",
        types: "  se: {seq: [{id: v, type: str, size-eos: true}]}",
        instances: "",
        given: ("z", r#"{"v":"zyx"}"#),
    },
    Whole {
        name: "repeat expr computed str",
        seq: "  - {id: z, type: u1, repeat: expr, repeat-expr: d.to_i - 1232}",
        types: "",
        instances: "",
        given: ("z", "[122,121]"),
    },
    Whole {
        name: "value array used",
        seq: r#"  - {id: z, type: u1, if: "va[1] == 3"}"#,
        types: "",
        instances: "  va: {value: arr}",
        given: ("z", "122"),
    },
    Whole {
        name: "value struct used",
        seq: r#"  - {id: z, type: u1, if: "vs.q == 5"}"#,
        types: "",
        instances: "  vs: {value: sb}",
        given: ("z", "122"),
    },
    Whole {
        name: "value string used",
        seq: r#"  - {id: z, size: "vt.length", if: "vt == s"}"#,
        types: "",
        instances: r#"  vt: {value: "s + d.substring(0, 0)"}"#,
        given: ("z", r#""7a797877""#),
    },
    Whole {
        name: "value bytes used",
        seq: r#"  - {id: z, size: "vb.length - vb[1]", if: "vb == b"}"#,
        types: "",
        instances: "  vb: {value: b}",
        given: ("z", r#""7a""#),
    },
    Whole {
        name: "value float used",
        seq: r#"  - {id: z, type: u1, if: "vf > 1"}"#,
        types: "",
        instances: "  vf: {value: f * 2}",
        given: ("z", "122"),
    },
    Whole {
        name: "value list used",
        seq: r#"  - {id: z, type: u1, if: "vl[n - 1] == 300"}"#,
        types: "",
        instances: r#"  vl: {value: "[n, 300]"}"#,
        given: ("z", "122"),
    },
    Whole {
        name: "value io used",
        seq: r#"  - {id: z, size: "vi.size"}"#,
        types: "",
        instances: "  vi: {value: sb._io}",
        given: ("z", r#""7a7978""#),
    },
    Whole {
        name: "value of element",
        seq: r#"  - {id: z, type: u1, if: "ve.y == 9"}"#,
        types: "",
        instances: r#"  ve: {value: "pts[n - 1]"}"#,
        given: ("z", "122"),
    },
    Whole {
        name: "unnamed field",
        seq: r"  - {size: 1}
  - {id: z, type: u1}",
        types: "",
        instances: "",
        given: ("z", "121"),
    },
    Whole {
        name: "custom keys",
        seq: "  - {id: z, type: u1, -orig-id: Z, -x: {a: 1}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch with str",
        seq: "  - {id: z, size: 2, type: {switch-on: n, cases: {2: str, _: sub}}}",
        types: "",
        instances: "",
        given: ("z", r#""zy""#),
    },
    // The size is that of the cases that are bytes or a structure: a number
    // takes the bytes it has.
    Whole {
        name: "switch number beside a size",
        seq: "  - {id: z, size: 3, type: {switch-on: n, cases: {2: u1, _: sub}}}
  - {id: z2, type: u1}",
        types: "",
        instances: "",
        given: ("z2", "121"),
    },
    Whole {
        name: "switch number beside a process",
        seq: "  - {id: z, size: 1, process: xor(1), type: {switch-on: n, cases: {2: u1, _: sub}}}
  - {id: z2, type: u1}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "switch number beside a terminator",
        seq: "  - {id: z, terminator: 1, type: {switch-on: n, cases: {2: u1, _: sub}}}
  - {id: z2, type: u1}",
        types: "",
        instances: "",
        given: ("z2", "121"),
    },
    Whole {
        name: "switch else raw",
        seq: "  - {id: z, size: 2, type: {switch-on: n, cases: {3: sub}}}",
        types: "",
        instances: "",
        given: ("z", r#""7a79""#),
    },
    Whole {
        name: "switch repeated on _index",
        seq: "  - {id: z, type: {switch-on: _index, cases: {0: u1, _: u2}}, repeat: expr, repeat-expr: 2}",
        types: "",
        instances: "",
        given: ("z", "[122,30841]"),
    },
    Whole {
        name: "switch repeated on previous",
        seq: r#"  - {id: z, type: {switch-on: "_index == 0 ? 0 : z.last", cases: {122: u2, _: u1}}, repeat: expr, repeat-expr: 2}"#,
        types: "",
        instances: "",
        given: ("z", "[122,30841]"),
    },
    Whole {
        name: "bits then bytes",
        seq: r"  - {id: z, type: b4}
  - {id: z2, type: u1}",
        types: "",
        instances: "",
        given: ("z2", "121"),
    },
    Whole {
        name: "instances after the last structure",
        seq: "  - {id: z, type: p}\n",
        types: "  p: {seq: [{id: a, type: b4}], instances: {w: {type: u1}, x: {size: 2}}}\n",
        instances: "",
        given: ("z", r#"{"a":7,"w":121,"x":"7877"}"#),
    },
    Whole {
        name: "two instances asked for by one field",
        seq: "  - {id: z, size: x - w}\n",
        types: "",
        instances: "  w: {type: u1}\n  x: {type: u1}\n",
        given: ("z", "\"78\""),
    },
    Whole {
        name: "bits after a structure",
        seq: "  - {id: x, type: p}\n  - {id: z, type: b4}\n",
        types: "  p: {seq: [{id: a, type: b12}]}\n",
        instances: "",
        given: ("z", "9"),
    },
    Whole {
        name: "bits into a structure",
        seq: "  - {id: x, type: b4}\n  - {id: z, type: p}\n",
        types: "  p: {seq: [{id: a, type: b4}, {id: b, type: u1}]}\n",
        instances: "",
        given: ("z", r#"{"a":10,"b":121}"#),
    },
    Whole {
        name: "bits over elements",
        seq: "  - {id: z, type: p, repeat: expr, repeat-expr: 2}\n",
        types: "  p: {seq: [{id: a, type: b12}]}\n",
        instances: "",
        given: ("z", r#"[{"a":1959},{"a":2424}]"#),
    },
    Whole {
        name: "bits repeated",
        seq: "  - {id: z, type: b4, repeat: expr, repeat-expr: 3}",
        types: "",
        instances: "",
        given: ("z", "[7,10,7]"),
    },
    Whole {
        name: "b1 as bool",
        seq: r"  - {id: z, type: b1}
  - {id: z2, type: b1}
  - {id: z3, type: u1, if: z2 and not z}",
        types: "",
        instances: "",
        given: ("z3", "121"),
    },
    Whole {
        name: "b1 to_i",
        seq: r"  - {id: z, type: b1}
  - {id: z2, size: z.to_i + 1}",
        types: "",
        instances: "",
        given: ("z2", r#""79""#),
    },
    Whole {
        name: "instance if",
        seq: "",
        types: "",
        instances: "  w: {pos: 4, type: u1, if: n == 2}",
        given: ("w", "5"),
    },
    Whole {
        name: "instance pos computed",
        seq: "",
        types: "",
        instances: "  w: {pos: n * 2, type: u1}",
        given: ("w", "5"),
    },
    Whole {
        name: "instance size eos",
        seq: "",
        types: "",
        instances: "  w: {pos: 50, size-eos: true}",
        given: ("w", r#""7877""#),
    },
    Whole {
        name: "repeat eos in type",
        seq: "  - {id: z, size: 3, type: se}",
        types: "  se: {seq: [{id: v, type: u1, repeat: eos}]}",
        instances: "",
        given: ("z", r#"{"v":[122,121,120]}"#),
    },
    Whole {
        name: "repeat until _io.eof",
        seq: "  - {id: z, size: 3, type: se}",
        types: "  se: {seq: [{id: v, type: u1, repeat: until, repeat-until: _io.eof}]}",
        instances: "",
        given: ("z", r#"{"v":[122,121,120]}"#),
    },
    Whole {
        name: "valid on repeated",
        seq: "  - {id: z, type: u1, repeat: expr, repeat-expr: 3, valid: {max: 122}}",
        types: "",
        instances: "",
        given: ("z", "[122,121,120]"),
    },
    Whole {
        name: "valid _ in expr",
        seq: "  - {id: z, type: u1, valid: {expr: _ > 100 and _ < 200}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "valid min max computed",
        seq: "  - {id: z, type: u1, valid: {min: n, max: n + 200}}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "valid on struct",
        seq: "  - {id: z, type: sub, valid: {expr: _.q == 122}}",
        types: "",
        instances: "",
        given: ("z", r#"{"q":122,"pe":123}"#),
    },
    Whole {
        name: "valid on instance",
        seq: "",
        types: "",
        instances: "  w: {pos: 4, type: u1, valid: 5}",
        given: ("w", "5"),
    },
    Whole {
        name: "param int widths",
        seq: r#"  - {id: z, type: "pa(true, neg, 7)"}"#,
        types: "  pa: {params: [{id: p, type: bool}, {id: r, type: s8}, {id: t, type: b3}], seq: [{id: v, type: u1, if: p and r < 0 and t == 7}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param passed down",
        seq: "  - {id: z, type: pa(n)}",
        types: r"  pa: {params: [{id: p, type: u1}], seq: [{id: v, type: pb(p + 1)}]}
  pb: {params: [{id: p, type: u1}], seq: [{id: v, size: p}]}",
        instances: "",
        given: ("z", r#"{"v":{"v":"7a7978"}}"#),
    },
    Whole {
        name: "param string down",
        seq: "  - {id: z, type: pa(s)}",
        types: r#"  pa: {params: [{id: p, type: str}], seq: [{id: v, type: pb(p + "x")}]}
  pb: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}"#,
        instances: "",
        given: ("z", r#"{"v":{"v":"7a7978777a"}}"#),
    },
    Whole {
        name: "param string as switch",
        seq: "  - {id: z, type: pa(s)}",
        types: r#"  pa: {params: [{id: p, type: str}], seq: [{id: v, type: {switch-on: p, cases: {'"AbcA"': u1, _: u2}}}]}"#,
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "param bytes as key",
        seq: "  - {id: z, type: pa(b)}",
        types: "  pa: {params: [{id: p, type: bytes}], seq: [{id: v, size: 2, process: xor(p)}]}",
        instances: "",
        given: ("z", r#"{"v":"7f7a"}"#),
    },
    Whole {
        name: "param bytes as valid",
        seq: r#"  - {id: z, type: "pa([0x7a, 0x79])"}"#,
        types: "  pa: {params: [{id: p, type: bytes}], seq: [{id: v, size: 2, valid: p}]}",
        instances: "",
        given: ("z", r#"{"v":"7a79"}"#),
    },
    Whole {
        name: "param struct member string",
        seq: "  - {id: z, type: pa(_root)}",
        types: r#"  pa: {params: [{id: p, type: t}], seq: [{id: v, type: u1, if: p.s == "AbcA"}]}"#,
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "strz include",
        seq: "  - {id: z, type: strz, terminator: 0x78, include: true}",
        types: "",
        instances: "",
        given: ("z", r#""zyx""#),
    },
    Whole {
        name: "str size terminator pad",
        seq: "  - {id: z, type: str, size: 8, terminator: 0x77}",
        types: "",
        instances: "",
        given: ("z", r#""zyx""#),
    },
    Whole {
        name: "process on type",
        seq: "  - {id: z, type: sub, size: 1, process: xor(1)}",
        types: "",
        instances: "",
        given: ("z", r#"{"q":123,"pe":124}"#),
    },
    Whole {
        name: "process repeated",
        seq: "  - {id: z, size: 1, process: xor(1), repeat: expr, repeat-expr: 2}",
        types: "",
        instances: "",
        given: ("z", r#"["7b","78"]"#),
    },
    Whole {
        name: "process twice",
        seq: "  - {id: z, type: se, size: 2, process: xor(1)}",
        types: "  se: {seq: [{id: v, size: 2, process: xor(1)}]}",
        instances: "",
        given: ("z", r#"{"v":"7a79"}"#),
    },
    Whole {
        name: "process with terminator",
        seq: "  - {id: z, terminator: 0x77, process: xor(1)}",
        types: "",
        instances: "",
        given: ("z", r#""7b7879""#),
    },
    Whole {
        name: "instance in processed type",
        seq: "  - {id: z, type: se, size: 3, process: xor(1)}",
        types: "  se: {seq: [{id: v, type: u1}], instances: {w: {pos: 2, type: u1}}}",
        instances: "",
        given: ("z", r#"{"v":123,"w":121}"#),
    },
    Whole {
        name: "nested type path",
        seq: r#"  - {id: z, type: "outer::inner"}"#,
        types: "  outer: {types: {inner: {seq: [{id: v, type: u1}]}}}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    // `w` in `w` is the structure that is being read.
    Whole {
        name: "instance that reads what it is in",
        seq: "  - {id: z, type: se}",
        types: "  se: {seq: [{id: v, type: u1}], instances: {w: {pos: 4, type: se}}}",
        instances: "",
        given: ("z", r#"{"v":122,"w":{"v":5,"w":{"path":"z/w"}}}"#),
    },
    Whole {
        name: "values asked of an instance that reads what it is in",
        seq: "  - {id: z, type: se}",
        types: r"  se:
    seq: [{id: v, type: u1}]
    instances:
      w: {pos: 4, type: se}
      c: {value: w.as<se>}
      x: {value: w.w.w.v + 1}
      y: {pos: w.v, type: u1}",
        instances: "",
        given: (
            "z",
            concat!(
                r#"{"v":122,"w":{"v":5,"w":{"path":"z/w"},"c":{"path":"z/w"},"x":6,"y":3},"#,
                r#""c":{"path":"z/w"},"x":6,"y":3}"#
            ),
        ),
    },
    Whole {
        name: "type array arg made",
        seq: "  - {id: z, type: pa(n + 1)}",
        types: "  pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}",
        instances: "",
        given: ("z", r#"{"v":"7a7978"}"#),
    },
    Whole {
        name: "place kept from repeat-until",
        seq: "
  - {id: u, type: u1, repeat: until, repeat-until: at == 21 and _ == 120}
  - {id: w, size: at - 20}
",
        types: "",
        instances: "  at: {value: _io.pos}\n",
        given: ("w", r#""77""#),
    },
    Whole {
        name: "place where a structure ended",
        seq: "
  - {id: l, type: lw}
  - {id: w, size: l.at - 20}
",
        types: "  lw: {seq: [{id: x, type: u1}], instances: {at: {value: _io.pos}}}\n",
        instances: "",
        given: ("w", r#""79""#),
    },
    Whole {
        name: "integer or float",
        seq: "",
        types: "",
        instances: "  w: {value: '(n == 2 ? 3 : 2.5) / 2'}\n",
        given: ("w", "1.5"),
    },
    Whole {
        name: "structure under an if",
        seq: "
  - {id: l, type: lw}
  - {id: w, size: o.x - 121}
",
        types: "  lw: {seq: [{id: x, type: u1}]}\n",
        instances: "  o: {value: l, if: l.x > 0}\n",
        given: ("w", r#""79""#),
    },
    Whole {
        name: "place as a key",
        seq: "
  - {id: w, size: 1, process: xor(at)}
",
        types: "",
        instances: "  at: {value: _io.pos}\n",
        given: ("w", r#""6f""#),
    },
    Whole {
        name: "aliases and merged keys",
        seq: "
  - &one {id: u, type: u1}
  - {<<: *one, id: v}
  - {<<: [{id: w}, *one]}
",
        types: "",
        instances: "",
        given: ("w", "120"),
    },
    Whole {
        name: "name that is a boolean",
        seq: "  - {id: on, type: yes}\n",
        types: "  true: {seq: [{id: off, type: u1}]}\n",
        instances: "",
        given: ("true", r#"{"false":122}"#),
    },
    Whole {
        name: "choice of an integer or a float",
        seq: "  - {id: z, type: u1, if: either / 3 == 0.5}\n",
        types: "",
        instances: "  either: {pos: 8, type: {switch-on: n, cases: {1: u1, 2: f4}}}\n",
        given: ("z", "122"),
    },
    Whole {
        name: "half of an integer that may be a float",
        seq: "",
        types: "",
        instances: "  either: {pos: 6, type: {switch-on: n, cases: {1: f4, 2: u1}}}
  half: {value: either / 2}\n",
        given: ("half", "0.5"),
    },
    Whole {
        name: "integer in a list of floats that is handed",
        seq: "  - {id: z, type: 'lf([n, 0.5])'}\n",
        types: "  lf: {params: [{id: l, type: 'f8[]'}], seq: [{id: a, type: u1, if: 'l[0] / 4 == 0.5'}]}\n",
        instances: "",
        given: ("z", r#"{"a":122}"#),
    },
    Whole {
        name: "contents that are decoded",
        seq: "  - {id: z, contents: [123, 120], process: xor(1)}\n",
        types: "",
        instances: "",
        given: ("z", r#""7b78""#),
    },
    Whole {
        name: "string of a choice that decodes the bytes of others",
        seq: "  - {id: z, type: {switch-on: n, cases: {1: pt, 2: str}}, size: 2, process: xor(1)}\n",
        types: "",
        instances: "",
        given: ("z", r#""zy""#),
    },
    Whole {
        name: "expr/element of a list written out",
        seq: r#"  - {id: z, type: u1, if: "[[n, 300], [n, 400]][0][1] == 300"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/element of an array",
        seq: r#"  - {id: z, type: u1, if: "w[0][1] == 300"}"#,
        types: "",
        instances: r#"  w: {value: "[[n, 300], [n, 400]]"}"#,
        given: ("z", "122"),
    },
    Whole {
        name: "expr/element of a list at a place that is not a constant, asked for more than its number",
        seq: r#"  - {id: x, type: sub}
  - {id: z, type: u1, if: "[sb, x][n - 1].q == 122"}"#,
        types: "",
        instances: "",
        given: ("z", "121"),
    },
    Whole {
        name: "expr/method: to_i",
        seq: r#"  - {id: z, type: u1, if: "[d, s][0].to_i(16) == 4660"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/a float where an integer is wanted",
        seq: r#"  - {id: x, type: p}
  - {id: z, type: u1, if: "[x, x][0].a > 1.5"}"#,
        types: "  p: {seq: [{id: a, type: f4}]}",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/bytes compared with no constant",
        seq: r#"  - {id: z, type: u1, if: "[sb.q, 3, 1, 9].as<bytes> == b"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/a computed value compared with bytes (a list of bytes, in a list)",
        seq: r#"  - {id: z, type: u1, if: "[b, [n].as<bytes>][1] == [2]"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/array: min of bytes (one of them being a list)",
        seq: r#"  - {id: z, type: u1, if: "[b, [n].as<bytes>].min == [2]"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/order of bytes",
        seq: r#"  - {id: z, type: u1, if: "[sb.q, 3].as<bytes> < b"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "valid/on bytes with other than a constant",
        seq: "",
        types: "",
        instances: r#"  w: {pos: 4, size: 2, valid: "[sb.q, 3]"}"#,
        given: ("w", r#""0503""#),
    },
    Whole {
        name: "expr/_sizeof of what has no fixed size",
        seq: r#"  - {id: z, type: u1, if: "pts[1]._sizeof == 2"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "size of a number of an element, in the data",
        seq: "",
        types: "",
        instances: r#"  w: {value: "pts[1].x._sizeof"}"#,
        given: ("w", "1"),
    },
    Whole {
        name: "size of a choice of one type",
        seq: r"  - {id: x, type: {switch-on: n, cases: {2: pt, _: pt}}}
  - {id: z, type: u1, if: x._sizeof == 2}",
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "expr/a float that has no name as a value",
        seq: r"  - {type: f4, repeat: until, repeat-until: _ > 1.0}
  - {id: z, type: u1}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "valid/on a float with other than a number written out",
        seq: r"  - {id: x, type: f4, valid: {min: f}}
  - {id: z, type: u1}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "valid/on a float with an integer of more than 53 bits",
        seq: r"  - {id: x, type: f4, valid: {min: 0x20000000000001}}
  - {id: z, type: u1}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "process/on contents",
        seq: "  - {id: z, contents: [123], process: xor(1)}",
        types: "",
        instances: "",
        given: ("z", r#""7b""#),
    },
    Whole {
        name: "process/on a string",
        seq: "  - {id: z, size: 1, process: xor(1), type: {switch-on: n, cases: {2: str, _: sub}}}",
        types: "",
        instances: "",
        given: ("z", r#""z""#),
    },
    Whole {
        name: "encoding/cannot write a constant",
        seq: r#"  - {id: z, type: u1, if: 'b.to_s("ASCII") != "\ufffd"'}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/an array of integers handed as one of floats",
        seq: r#"  - {id: z, size: 1, process: "same(n == 2 ? arr : flts)"}"#,
        types: "",
        instances: "",
        given: ("z", r#""7a""#),
    },
    Whole {
        name: "expr/array: max of numbers some with a sign and some without",
        seq: r"  - {id: x, type: {switch-on: n, cases: {2: u8, 3: s8}}, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: x.max > 5}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/number with a sign or without, where which it is is not kept",
        seq: r#"  - {id: x, type: {switch-on: n, cases: {2: u8, 3: s8}}, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[n - 1] > 5"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    // An array asked while its elements are read, or elements read again.
    Whole {
        name: "bits/element read again from a place that a value decides",
        seq: r#"  - {id: x, type: p, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[n - 1].a"}"#,
        types: "  p: {seq: [{id: a, type: b1}, {id: c, type: b2}, {id: g, type: b8, if: a}]}",
        instances: "",
        given: ("z", "119"),
    },
    Whole {
        name: "expr/element of the array it is in, other than the one before it",
        seq: r#"  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2].c == 121"}"#,
        types: r#"  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.x[0].a == 122"}]}"#,
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "expr/element read again inside itself",
        seq: r#"  - {id: x, type: p(_index), repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[1].c == 119"}"#,
        types: r#"  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 0 or _parent.x[_root.n - 2].c == 121"}]}"#,
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/element that is bytes of the array it is in, while an element is read again",
        seq: r#"  - {id: x, size: "_index == 0 ? 1 : x[0].length + 1", repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[n].length"}"#,
        types: "",
        instances: "",
        given: ("z", r#""7978""#),
    },
    Whole {
        name: "expr/element that is bytes: the last of the array it is in, where an element is read",
        seq: r#"  - {id: x, size: "_index > 0 and x.last == [122] ? 2 : 1", repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[1].length"}"#,
        types: "",
        instances: "",
        given: ("z", r#""7a79""#),
    },
    Whole {
        name: "expr/array: min of the array it is in, while an element is read again",
        seq: r#"  - {id: x, type: str, size: '_index > 0 and x.min == "z" ? 2 : 1', repeat: expr, repeat-expr: 3}
  - {id: z, size: "x[1].length"}"#,
        types: "",
        instances: "",
        given: ("z", r#""7a79""#),
    },
    Whole {
        name: "expr/the array it is in, handed while an element is read again",
        seq: r#"  - {id: x, size: 1, process: same(x), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[1][0] == 121"}"#,
        types: "",
        instances: "",
        given: ("z", "119"),
    },
    Whole {
        name: "expr/element that takes what cannot be named from here",
        seq: r#"  - {id: x, type: p, repeat: expr, repeat-expr: 2}
  - {id: z, size: "x[_index].l[1].v - 118", repeat: expr, repeat-expr: 2}"#,
        types: r"  p: {seq: [{id: c, type: u1}, {id: l, type: r(c), repeat: expr, repeat-expr: 2}]}
  r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k > 0}]}",
        instances: "",
        given: ("z", r#"["7877","7a7978"]"#),
    },
    Whole {
        name: "element read again inside itself, of the type that each chooses",
        seq: r#"  - {id: x, type: {switch-on: _index % 2, cases: {0: p(_index), 1: pt}}, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2].as<p>.c == 122"}"#,
        types: r#"  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 2 and _parent.x[1].as<pt>.y == 120"}]}"#,
        instances: "",
        given: ("z", "121"),
    },
    Whole {
        name: "element read again inside itself, by an array that it holds",
        seq: r#"  - {id: x, type: p(_index), repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[1].l[0].w == 122"}"#,
        types: r#"  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: l, type: r(i), repeat: expr, repeat-expr: "i == 0 ? 1 : 2"}]}
  r: {params: [{id: k, type: u1}], seq: [{id: v, type: u1}, {id: w, type: u1, if: "k == 1 and _parent._parent.x[0].l[0].v == 121"}]}"#,
        instances: "",
        given: ("z", "119"),
    },
    Whole {
        name: "expr/field that is not read yet (asked for through a structure, once it is read)",
        seq: r"  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 121}",
        types: "  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "expr/_parent of a root (the first type inside itself)",
        seq: r"  - {id: x, type: p, if: n == 2}
  - {id: g, type: u1, if: n == 2 or _parent.as<p>.k == 122}
  - {id: z, type: u1, if: n == 2}",
        types: "  p: {seq: [{id: k, type: u1}, {id: i, type: t}]}",
        instances: "",
        given: ("z", "119"),
    },
    // What a choice of types reads is of one sort where its types are.
    Whole {
        name: "member of a choice of one type",
        seq: r"  - {id: x, type: {switch-on: n, cases: {2: sub, 3: sub}}}
  - {id: z, type: u1, if: x.q == 122}",
        types: "",
        instances: "",
        given: ("z", "121"),
    },
    Whole {
        name: "choice of floats compared",
        seq: r"  - {id: x, type: {switch-on: n, cases: {2: f4, _: f8}}}
  - {id: z, type: u1, if: x > 1.5}",
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "choice of strings compared with a constant",
        seq: r#"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: u1, if: 'x == "zy"'}"#,
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "choice of strings compared with a field",
        seq: r"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: u1, if: x != s}",
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "order of a choice of strings",
        seq: r"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: u1, if: x > s}",
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "substring of a choice of strings",
        seq: r#"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: u1, if: 'x.substring(0, 1) == "z"'}"#,
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "length of a choice of strings",
        seq: r"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, size: x.length}",
        types: "",
        instances: "",
        given: ("z", r#""7877""#),
    },
    Whole {
        name: "cast of a choice of strings",
        seq: r#"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: strz}}}
  - {id: z, type: u1, if: 'x.as<str> == "zy"'}"#,
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "min of a list with a choice of strings",
        seq: r#"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: u1, if: '["zz", x].min == "zy"'}"#,
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "choice of strings handed",
        seq: r#"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: pa(x + "a")}"#,
        types: "  pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}",
        instances: "",
        given: ("z", r#"{"v":"78777a"}"#),
    },
    Whole {
        name: "valid on a choice of strings",
        seq: r#"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}, valid: '"zy"'}
  - {id: z, type: u1}"#,
        types: "",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "valid with a choice of strings",
        seq: r"  - {id: x, size: 2, type: {switch-on: n, cases: {2: str, _: str}}}
  - {id: z, type: str, size: 2, valid: {max: x}}",
        types: "",
        instances: "",
        given: ("z", r#""xw""#),
    },
    // Casts, to what a value is less, to bits, to conditions, and to and from
    // floats.
    Whole {
        name: "cast of a float",
        seq: r#"  - {id: z, type: u1, if: "(f * 2).as<u1> == 3"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "cast to a float",
        seq: r#"  - {id: z, type: u1, if: "n.as<f4> == 2.0"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "cast to bits",
        seq: r#"  - {id: z, type: u1, if: "n.as<b3> == 2"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "cast to bool",
        seq: r#"  - {id: x, type: b1}
  - {id: z, type: u1, if: "not x.as<bool>"}"#,
        types: "",
        instances: "",
        given: ("z", "121"),
    },
    Whole {
        name: "cast to struct",
        seq: r#"  - {id: z, type: u1, if: "sb.as<struct>._io.size == 3"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "cast to io",
        seq: r#"  - {id: z, type: u1, if: "sb._io.as<io>.size == 3"}"#,
        types: "",
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "instance in a stream seen as one",
        seq: "",
        types: "",
        instances: "  w: {io: sb._io.as<io>, pos: 0, type: u1}",
        given: ("w", "5"),
    },
    Whole {
        name: "value of a cast to bits",
        seq: "",
        types: "",
        instances: "  w: {value: n.as<b3>}",
        given: ("w", "2"),
    },
    Whole {
        name: "value of a cast of a float",
        seq: "",
        types: "",
        instances: "  w: {value: (f * 2).as<u1>}",
        given: ("w", "3"),
    },
    // Parameters of any type, which are cast.
    Whole {
        name: "number handed as a value of any type",
        seq: "  - {id: z, type: pa(n)}",
        types: "  pa: {params: [{id: p, type: any}], seq: [{id: v, type: u1, if: p.as<u1> == 2}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "structure handed as a value of any type",
        seq: "  - {id: z, type: pa(sb)}",
        types: "  pa: {params: [{id: p, type: any}], seq: [{id: v, type: u1, if: p.as<sub>.q == 5}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "structure handed as a value of any type, and not looked at",
        seq: "  - {id: z, type: pa(sb)}",
        types: "  pa: {params: [{id: p, type: any}], seq: [{id: v, type: u1}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "expr/element of a parameter",
        seq: "  - {id: z, type: pa(arr)}",
        types: r#"  pa: {params: [{id: p, type: "u1[]"}], seq: [{id: v, type: u1, if: "p[_root.n] == 1"}]}"#,
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "expr/element of an array that an element of an array does not read",
        seq: r#"  - {id: x, type: p, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[1].l[0] == 121"}"#,
        types: r#"  p: {seq: [{id: a, type: u1}], instances: {l: {value: "[a, 300]"}}}"#,
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "expr/element of an array that another structure does not read, at a place that is not a constant",
        seq: r#"  - {id: x, type: p}
  - {id: z, type: u1, if: "x.l[n - 1] == 300"}"#,
        types: r#"  p: {seq: [{id: a, type: u1}], instances: {l: {value: "[a, 300]"}}}"#,
        instances: "",
        given: ("z", "121"),
    },
    // What a function is handed: `same` does not look at it.
    Whole {
        name: "expr/a stream as a value",
        seq: "  - {id: z, size: 1, process: same(_io)}",
        types: "",
        instances: "",
        given: ("z", r#""7a""#),
    },
    // What a function is handed: `same` does not look at it.
    Whole {
        name: "process/argument that is a structure",
        seq: "  - {id: z, size: 1, process: same(sb)}",
        types: "",
        instances: "",
        given: ("z", r#""7a""#),
    },
    Whole {
        name: "process/argument that is an array of structures",
        seq: "  - {id: z, size: 1, process: same(pts)}",
        types: "",
        instances: "",
        given: ("z", r#""7a""#),
    },
    Whole {
        name: "instance/with no position, after one that is not read",
        seq: "  - {id: z, type: u1}",
        types: "",
        instances: "  v: {size: 1, process: same(sb)}\n  w: {type: u1}",
        given: ("w", "120"),
    },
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

/// What is left: what Kaitai reads and trame does not yet, each under the
/// name by which it is refused, where it has one. A name that is there twice
/// says between parentheses what is meant.
const LEFT: &[Whole] = &[
    // Bits: `7a 79 78 77` is 011 11010 01111001 01111000 01110111.
    // To read the instance moves the stream, which forgets the rest of the byte.
    Whole {
        name: "bits/before an instance that an expression needs",
        seq: r#"  - {id: x, type: b3}
  - {id: z, type: b5, if: "pts[0].x == 5"}"#,
        types: "",
        instances: "",
        given: ("z", "15"),
    },
    Whole {
        name: "bits/in a repeated choice that starts inside a byte",
        seq: r"  - {id: x, type: b3}
  - {id: z, type: {switch-on: x, cases: {3: b3, 2: b5}}, repeat: expr, repeat-expr: 2}",
        types: "",
        instances: "",
        given: ("z", "[6,4]"),
    },
    Whole {
        name: "bits/in a choice that each element makes",
        seq: "  - {id: z, type: {switch-on: _index, cases: {0: b3, 1: b5}}, repeat: expr, repeat-expr: 2}",
        types: "",
        instances: "",
        given: ("z", "[3,26]"),
    },
    Whole {
        name: "bits/that end inside a byte of a repeated structure that may take less than a byte",
        seq: "  - {id: z, type: p, repeat: until, repeat-until: _.a == 4}",
        types: "  p: {seq: [{id: a, type: b3}]}",
        instances: "",
        given: ("z", r#"[{"a":3},{"a":6},{"a":4}]"#),
    },
    // An array asked while its elements are read, or elements read again.
    Whole {
        name: "expr/field that is read later, in a structure inside itself",
        seq: "  - {id: x, type: p}",
        types: "  p: {seq: [{id: a, type: u1}, {id: i, type: p, if: a == 122}, {id: m, type: u1}], instances: {far: {pos: _parent.as<p>.m - 119, type: u1, if: a == 121}}}",
        instances: "",
        given: ("far", "65"),
    },
    Whole {
        name: "expr/field that is not read yet (an array, asked for through a structure)",
        seq: r"  - {id: x, type: p}
  - {id: l, type: u1, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: x.v == 121}",
        types: "  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.l.first}}}",
        instances: "",
        given: ("z", "119"),
    },
    Whole {
        name: "expr/field that is not read yet (asked for through the last element)",
        seq: r"  - {id: x, type: p, repeat: expr, repeat-expr: 2}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.last.v == 120}",
        types: "  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
        instances: "",
        given: ("z", "119"),
    },
    Whole {
        name: "expr/field that is not read yet (asked for through a structure, under a condition)",
        seq: r"  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: z, type: u1, if: x.v == 121}",
        types: "  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m, if: a == 122}}}",
        instances: "",
        given: ("z", "120"),
    },
    Whole {
        name: "expr/field that is not read yet (asked for through one of two structures of a type)",
        seq: r"  - {id: x, type: p}
  - {id: m, type: u1}
  - {id: y, type: p}
  - {id: z, type: u1, if: x.v == y.v}",
        types: "  p: {seq: [{id: a, type: u1}], instances: {v: {value: _root.m}}}",
        instances: "",
        given: ("z", "119"),
    },
    Whole {
        name: "expr/array that is still being read, for a value worked out when it is asked for",
        seq: r#"  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2].c == 119"}"#,
        types: r#"  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 2 and _parent.x[0].m == 2"}], instances: {m: {value: _parent.x.size}}}"#,
        instances: "",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/element asked for what depends on where its stream stands when it is asked for",
        seq: r#"  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: "x[2].c == 119"}"#,
        types: r#"  p: {params: [{id: i, type: u1}], seq: [{id: a, type: u1}, {id: c, type: u1, if: "i == 2 and _parent.x[0].m == 23"}], instances: {m: {value: _io.pos}}}"#,
        instances: "",
        given: ("z", "122"),
    },
    // Values compared.
    // Where a stream is, when that is asked.
    Whole {
        name: "expr/array or structure in an instance that depends on where the stream is",
        seq: r#"  - {id: z, type: u1, if: "w[0] == 20"}"#,
        types: "",
        instances: r#"  w: {value: "[_io.pos, 300]"}"#,
        given: ("z", "122"),
    },
    Whole {
        name: "expr/cast in an instance that depends on where the stream is",
        seq: r#"  - {id: x, type: {switch-on: n, cases: {2: sub, 3: pt}}}
  - {id: z, type: u1, if: "w == 143"}"#,
        types: "",
        instances: r#"  w: {value: "_io.pos + x.as<sub>.q"}"#,
        given: ("z", "121"),
    },
    Whole {
        name: "expr/element in an instance that depends on where the stream is",
        seq: r#"  - {id: z, type: u1, if: "w == 5"}"#,
        types: "",
        instances: r#"  w: {value: "arr[_io.pos - 20]"}"#,
        given: ("z", "122"),
    },
    Whole {
        name: "expr/number with a sign or without, that depends on where the stream is",
        seq: r"  - {id: x, type: u8}
  - {id: z, type: u1, if: w > 5}",
        types: "",
        instances: "  w: {value: (x + n) / _io.pos}",
        given: ("z", "122"),
    },
    Whole {
        name: "type/arguments that ask first for an instance that depends on where the stream is",
        seq: "  - {id: z, type: pa(w), size: w - 17}",
        types: "  pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p - 18}]}",
        instances: "  w: {value: _io.pos}",
        given: ("z", r#"{"v":"7a79"}"#),
    },
    Whole {
        name: "instance/that depends on where the stream is, asked for before by a field that may not ask",
        seq: r"  - {id: x, type: u1, if: n == 3 and w == 122}
  - {id: z, type: u1, if: w == 122}",
        types: "",
        instances: "  w: {pos: _io.pos, type: u1}",
        given: ("z", "122"),
    },
    Whole {
        name: "expr/place in a stream that is still read, asked from another structure",
        seq: "  - {id: z, type: pa(_io)}",
        types: "  pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 20}]}",
        instances: "",
        given: ("z", r#"{"v":122}"#),
    },
    Whole {
        name: "expr/stream of a structure, other than its size",
        seq: r"  - {id: x, type: p, size: 8}
  - {id: z, size: x.w._io.pos}",
        types: "  p: {seq: [{id: a, size: 2, type: sub}], instances: {w: {io: a._io, pos: 0, type: sub}}}",
        instances: "",
        given: ("z", r#""7a""#),
    },
    Whole {
        name: "expr/stream of one type of a choice, with no bytes of its own",
        seq: r"  - {id: x, type: {switch-on: n, cases: {2: sub, 3: pt}}}
  - {id: z, type: u1, if: x.as<sub>._io.pos == 21}",
        types: "",
        instances: "",
        given: ("z", "121"),
    },
    Whole {
        name: "expr/_io in what is read in another stream",
        seq: r#"  - {id: z, size: "l[1].v - 1"}"#,
        types: "  r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 52}]}",
        instances: "  l: {io: sb._io, pos: 0, type: r(_io.size), repeat: expr, repeat-expr: 2}",
        given: ("z", r#""7a79""#),
    },
    Whole {
        name: "instance/asked for by what is read in it",
        seq: "  - {id: z, type: u1, if: m.a == 5}",
        types: r"  p: {seq: [{id: a, type: u1}, {id: l, type: r}, {id: g, type: c, size: 2}]}
  c: {seq: [{id: v, size-eos: true}]}
  r: {seq: [{id: h, type: u1}], instances: {i: {io: _root.m.g._io, pos: 0, size: 1}}}",
        instances: r"  m: {pos: 4, type: p}
  m2: {pos: 4, type: p}",
        given: ("i", r#""01""#),
    },
    // Instances with no position: each is read where the stream is when it is
    // first asked for, by an expression or by who writes the data, which asks for
    // them in order once the fields are read.
    Whole {
        name: "instance/with no position",
        seq: r"  - {id: x, type: p}
  - {id: z, type: u1, if: x.w == 122}",
        types: "  p: {instances: {w: {io: _root._io, type: u1}}}",
        instances: "",
        given: ("z", "121"),
    },
    Whole {
        name: "instance/with no position, in a stream that is not that of its structure",
        seq: r"  - {id: x, type: p}
  - {id: z, type: u1, if: x.w == 122}",
        types: "  p: {instances: {w: {type: u1}}}",
        instances: "",
        given: ("z", "121"),
    },
    Whole {
        name: "instance/with no position, beside another in what is read of its stream",
        seq: "  - {id: x, type: p}",
        types: "  p: {instances: {v: {type: u1}}}",
        instances: "  w: {type: u1}",
        given: ("w", "121"),
    },
    Whole {
        name: "instance/with no position, before or after part of a byte",
        seq: r"  - {id: x, type: b3}
  - {id: z, type: u1, if: w == 121}",
        types: "",
        instances: "  w: {type: u1}",
        given: ("z", "120"),
    },
    Whole {
        name: "instance/with no position, asked for by a field that may not ask",
        seq: "  - {id: z, type: u1, if: n == 2 and w == 122}",
        types: "",
        instances: "  w: {type: u1}",
        given: ("z", "121"),
    },
    Whole {
        name: "instance/with no position, asked for where its stream may be elsewhere",
        seq: "  - {id: z, type: u1, if: y.a == 1}",
        types: "  p: {seq: [{id: v, type: u1, if: _parent.w == 5}, {id: a, type: u1}]}",
        instances: r"  w: {type: u1}
  y: {pos: 4, type: p}",
        given: ("z", "122"),
    },
    Whole {
        name: "instance/with no position, beside an expression that asks where a stream is",
        seq: "  - {id: z, type: u1, if: w + _io.pos == 143}",
        types: "",
        instances: "  w: {type: u1}",
        given: ("z", "121"),
    },
    Whole {
        name: "instance/with no position, one of several and asked for by an expression",
        seq: "  - {id: z, type: u1}",
        types: "",
        instances: r"  y: {pos: x - 121, type: u1}
  w: {type: u1}
  x: {type: u1}",
        given: ("y", "65"),
    },
    Whole {
        name: "instance/with no position, repeated to the end of its stream",
        seq: "  - {id: x, size: 32}",
        types: "",
        instances: "  w: {size: 0, repeat: eos}",
        given: ("w", "[]"),
    },
    Whole {
        name: "instance/with no position, repeated until a condition",
        seq: "  - {id: x, type: u1}",
        types: "",
        instances: "  w: {size: 0, repeat: until, repeat-until: n == 2}",
        given: ("w", r#"[""]"#),
    },
    Whole {
        name: "expr/where a stream stands after an instance with no position",
        seq: "  - {id: z, type: u1}",
        types: "",
        instances: r"  w: {type: u1}
  x: {pos: _io.pos, type: u1}",
        given: ("x", "120"),
    },
    Whole {
        name: "place of a stream after an instance with no position, in the data",
        seq: r"  - {id: x, type: u1, if: w == 122}
  - {id: z, type: u1, if: v == 22}",
        types: "",
        instances: r"  w: {type: u1}
  v: {value: _io.pos}",
        given: ("v", "22"),
    },
    // An element of a list of a length that no description says.
    Whole {
        name: "expr/element of a parameter (an array read as many times as a field says, at a place that its type reads)",
        seq: r#"  - {id: x, type: u1, repeat: expr, repeat-expr: n + 1}
  - {id: z, type: pa(x)}"#,
        types: r#"  pa: {params: [{id: p, type: "u1[]"}], seq: [{id: a, type: u1}, {id: v, type: u1, if: "p[a - 118] == 121"}]}"#,
        instances: "",
        given: ("z", r#"{"a":119,"v":122}"#),
    },
    Whole {
        name: "expr/element of an array that an element of an array does not read (one of a choice of types)",
        seq: r#"  - {id: x, type: {switch-on: _index, cases: {0: p, 1: p}}, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: "x[1].l[0] == 121"}"#,
        types: r#"  p: {seq: [{id: a, type: u1}], instances: {l: {value: "[a, 300]"}}}"#,
        instances: "",
        given: ("z", "120"),
    },
    // What a function is handed is the data of a structure where it was read:
    // reading ahead, and reading an element again, records nothing.
    Whole {
        name: "expr/a structure that is read later or read again, handed",
        seq: "  - {id: k, type: nest, repeat: expr, repeat-expr: 2}
  - {id: z, size: 1, process: 'same(k[0].w)'}",
        types: "  nest: {seq: [{id: w, type: sub}]}",
        instances: "",
        given: ("z", r#""78""#),
    },
    Whole {
        name: "expr/a value of what hands a structure to a function, read ahead or again",
        seq: "  - {id: k, type: nest, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: 'k[0].w.q == 0x7a'}",
        types: "  nest: {seq: [{id: w, type: sub}, {id: v, size: 0, process: same(w)}]}",
        instances: "",
        given: ("z", "120"),
    },
];

/// What does not work yet.
const GAPS: &[&str] = &[
    // Bits: `7a 79 78 77` is 011 11010 01111001 01111000 01110111.
    "read: bits/before an instance that an expression needs",
    "read: bits/in a repeated choice that starts inside a byte",
    "read: bits/in a choice that each element makes",
    "read: bits/that end inside a byte of a repeated structure that may take less than a byte",
    // An array asked while its elements are read, or elements read again.
    "read: expr/field that is read later, in a structure inside itself",
    "read: expr/field that is not read yet (an array, asked for through a structure)",
    "read: expr/field that is not read yet (asked for through the last element)",
    "read: expr/field that is not read yet (asked for through a structure, under a condition)",
    "read: expr/field that is not read yet (asked for through one of two structures of a type)",
    "read: expr/array that is still being read, for a value worked out when it is asked for",
    "read: expr/element asked for what depends on where its stream stands when it is asked for",
    // Values compared.
    // Where a stream is, when that is asked.
    "read: expr/array or structure in an instance that depends on where the stream is",
    "read: expr/cast in an instance that depends on where the stream is",
    "read: expr/element in an instance that depends on where the stream is",
    "read: expr/number with a sign or without, that depends on where the stream is",
    "read: type/arguments that ask first for an instance that depends on where the stream is",
    "read: instance/that depends on where the stream is, asked for before by a field that may not ask",
    "read: expr/place in a stream that is still read, asked from another structure",
    "read: expr/stream of a structure, other than its size",
    "read: expr/stream of one type of a choice, with no bytes of its own",
    "read: expr/_io in what is read in another stream",
    "read: instance/asked for by what is read in it",
    // Instances with no position: each is read where the stream is when it is
    // first asked for, by an expression or by who writes the data, which asks for
    // them in order once the fields are read.
    "read: instance/with no position",
    "read: instance/with no position, in a stream that is not that of its structure",
    "read: instance/with no position, beside another in what is read of its stream",
    "read: instance/with no position, before or after part of a byte",
    "read: instance/with no position, asked for by a field that may not ask",
    "read: instance/with no position, asked for where its stream may be elsewhere",
    "read: instance/with no position, beside an expression that asks where a stream is",
    "read: instance/with no position, one of several and asked for by an expression",
    "read: instance/with no position, repeated to the end of its stream",
    "read: instance/with no position, repeated until a condition",
    "read: expr/where a stream stands after an instance with no position",
    "read: place of a stream after an instance with no position, in the data",
    // An element of a list of a length that no description says.
    "read: expr/element of a parameter (an array read as many times as a field says, at a place that its type reads)",
    "read: expr/element of an array that an element of an array does not read (one of a choice of types)",
    "read: expr/a structure that is read later or read again, handed",
    "read: expr/a value of what hands a structure to a function, read ahead or again",
];
